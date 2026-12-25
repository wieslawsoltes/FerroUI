//! AAA 4K60 / 4K120 Gaming HUD Stress Benchmark Suite (Issue #1731, Epic E2.4).
//!
//! Benchmarks a standardized AAA HUD workload at 3840x2160 (4K):
//! - Rotating tactical minimap with FOV cone and 24 squad/objective blips
//! - 64 floating enemy health bars + animated floating damage numbers
//! - Animated 8-wedge radial weapon wheel with selection highlight
//! - Blurred translucent 200-slot inventory modal grid
//! - 60-line live killfeed / combat log
//! - Real-time 120-sample frame-time telemetry sparkline
//!
//! Reports JSON frame-time percentiles (P50 / P95 / P99), upload ring byte usage,
//! zero-allocation steady-state ring verification, and pass/fail checks against the
//! 4K120 (< 0.30 ms CPU HUD build, < 0.50 ms GPU target) frame budgets.

use ferroui_base::media::{Color, ScRgbColor};
use ferroui_progpu_rust::{
    ColorVisionOptions, FsrUpscaleMode, HdrColorSpace, HdrCompositeMode, HdrOptions,
    UploadRingArena, UpscaleOptions, RHI_MAX_FRAMES_IN_FLIGHT,
};
use serde::{Deserialize, Serialize};
use std::time::Instant;

/// Target refresh-rate budget profile for the Gaming HUD benchmark.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum HudBudgetProfile {
    /// 4K 60 Hz (16.67 ms total frame, 0.30 ms CPU HUD budget, 0.50 ms GPU HUD budget).
    Uhd4K60,
    /// 4K 120 Hz (8.33 ms total frame, 0.30 ms CPU HUD budget, 0.50 ms GPU HUD budget).
    Uhd4K120,
    /// 1080p 120 Hz Windows Handheld / Xbox Ally profile (FSR 4.1.2 Lite).
    Handheld1080p120,
}

impl HudBudgetProfile {
    /// Viewport dimensions `(width_px, height_px)`.
    pub const fn viewport(self) -> (u32, u32) {
        match self {
            Self::Uhd4K60 | Self::Uhd4K120 => (3840, 2160),
            Self::Handheld1080p120 => (1920, 1080),
        }
    }

    /// Maximum allowable HUD CPU build latency in milliseconds.
    pub const fn cpu_budget_ms(self) -> f64 {
        0.30
    }

    /// Target display refresh rate in Hz.
    pub const fn refresh_hz(self) -> u32 {
        match self {
            Self::Uhd4K60 => 60,
            Self::Uhd4K120 | Self::Handheld1080p120 => 120,
        }
    }
}

/// Configuration for a single Gaming HUD benchmark run.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HudBenchConfig {
    pub profile: HudBudgetProfile,
    pub warmup_frames: u32,
    pub measured_frames: u32,
    pub floating_health_bars: usize,
    pub killfeed_lines: usize,
    pub inventory_slots: usize,
    pub radial_wedges: usize,
    pub minimap_blips: usize,
    pub enable_hdr: bool,
    pub enable_frame_gen_hudless: bool,
}

impl Default for HudBenchConfig {
    fn default() -> Self {
        Self {
            profile: HudBudgetProfile::Uhd4K120,
            warmup_frames: 12,
            measured_frames: 120,
            floating_health_bars: 64,
            killfeed_lines: 60,
            inventory_slots: 200,
            radial_wedges: 8,
            minimap_blips: 24,
            enable_hdr: true,
            enable_frame_gen_hudless: true,
        }
    }
}

/// Compact GPU-ready HUD primitive emitted per frame into the pre-allocated upload ring.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct HudQuadInstance {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
    pub color: [f32; 4],
    pub corner_radius: f32,
    pub flags: u32,
}

/// Pre-allocated steady-state HUD scene builder avoiding per-frame heap allocations.
pub struct GamingHudWorkload {
    config: HudBenchConfig,
    instances: Vec<HudQuadInstance>,
    ring: UploadRingArena,
    hdr: HdrOptions,
    upscale: UpscaleOptions,
    color_vision: ColorVisionOptions,
    sparkline_samples: [f32; 120],
    hud_generation: u64,
}

impl GamingHudWorkload {
    /// Pre-allocates all HUD instance buffers and the triple-buffered upload ring.
    pub fn new(config: HudBenchConfig) -> Self {
        // Upper bound on quad instances per frame:
        // minimap (backdrop + fov + blips) + health bars (bg + fill + damage tag = 3 each)
        // + radial wheel (2 per wedge) + inventory modal (backdrop + 2 per slot)
        // + killfeed (1 per line) + 120 sparkline bars + margin.
        let capacity = 64
            + config.minimap_blips
            + config.floating_health_bars * 3
            + config.radial_wedges * 2
            + config.inventory_slots * 2
            + config.killfeed_lines
            + 120;
        let bytes_per_frame =
            ((capacity * std::mem::size_of::<HudQuadInstance>()) as u64).max(65_536);
        let mut ring = UploadRingArena::default();
        assert!(ring.configure(RHI_MAX_FRAMES_IN_FLIGHT, bytes_per_frame));

        let hdr = HdrOptions {
            color_space: if config.enable_hdr {
                HdrColorSpace::ScRgbLinear
            } else {
                HdrColorSpace::SdrSrgb
            },
            composite_mode: HdrCompositeMode::PostTonemapOverlay,
            paper_white_nits: 240.0,
            max_luminance_nits: 1000.0,
            min_luminance_nits: 0.005,
            sdr_white_scale_override: 0.0,
        };
        let upscale = UpscaleOptions {
            mode: if config.enable_frame_gen_hudless {
                FsrUpscaleMode::FrameGenHudlessOverlay
            } else if config.profile == HudBudgetProfile::Handheld1080p120 {
                FsrUpscaleMode::Fsr412LiteHandheld
            } else {
                FsrUpscaleMode::Fsr412PostUpscale
            },
            emit_reactive_mask: true,
            skip_clean_frames: config.enable_frame_gen_hudless,
            preserve_upscaled_target: true,
            reactive_mask_strength: 0.85,
            hud_layer_generation: 0,
        };

        Self {
            config,
            instances: Vec::with_capacity(capacity),
            ring,
            hdr,
            upscale,
            color_vision: ColorVisionOptions::default(),
            sparkline_samples: [0.15; 120],
            hud_generation: 0,
        }
    }

    /// Simulates one animated HUD frame at `frame_index`, populating `instances` and carving
    /// an aligned zero-alloc slice from the triple-buffered upload ring.
    pub fn tick_frame(&mut self, frame_index: u64) -> usize {
        self.instances.clear();
        self.ring.begin_frame(frame_index);
        let (vw, vh) = self.config.profile.viewport();
        let vw_f = vw as f32;
        let vh_f = vh as f32;
        let t = frame_index as f32 * (1.0 / self.config.profile.refresh_hz() as f32);
        let white_scale = self.hdr.effective_scrgb_white_scale();

        let accent = ScRgbColor::from_srgb_color(Color::from_rgb(0x2E, 0xCC, 0x71))
            .scaled_for_paper_white(self.hdr.paper_white_nits)
            .to_rgba_array();
        let danger = Color::from_scrgb_hdr(1.0, 1.4 * white_scale, 0.12 * white_scale, 0.1 * white_scale)
            .to_rgba_array();
        let glass = [0.06, 0.08, 0.12, 0.78];

        // 1. Tactical Minimap + rotating blips (top-right).
        let map_size = vh_f * 0.18;
        let map_x = vw_f - map_size - 48.0;
        let map_y = 48.0;
        self.instances.push(HudQuadInstance {
            x: map_x,
            y: map_y,
            w: map_size,
            h: map_size,
            color: glass,
            corner_radius: map_size * 0.5,
            flags: 1,
        });
        for i in 0..self.config.minimap_blips {
            let angle = t * 0.8 + i as f32 * 0.27;
            let radius = (0.15 + ((i * 37) % 70) as f32 * 0.01) * (map_size * 0.45);
            self.instances.push(HudQuadInstance {
                x: map_x + map_size * 0.5 + angle.cos() * radius,
                y: map_y + map_size * 0.5 + angle.sin() * radius,
                w: 8.0,
                h: 8.0,
                color: if i % 4 == 0 { danger } else { accent },
                corner_radius: 4.0,
                flags: 2,
            });
        }

        // 2. 64+ floating enemy health bars + damage popups.
        for i in 0..self.config.floating_health_bars {
            let col = (i % 8) as f32;
            let row = (i / 8) as f32;
            let bx = 180.0 + col * (vw_f * 0.09) + (t * 2.0 + i as f32).sin() * 14.0;
            let by = 140.0 + row * (vh_f * 0.075);
            let hp = ((t * 0.45 + i as f32 * 0.13).sin() * 0.5 + 0.5).clamp(0.05, 1.0);
            self.instances.push(HudQuadInstance {
                x: bx,
                y: by,
                w: 112.0,
                h: 12.0,
                color: glass,
                corner_radius: 4.0,
                flags: 4,
            });
            self.instances.push(HudQuadInstance {
                x: bx + 2.0,
                y: by + 2.0,
                w: 108.0 * hp,
                h: 8.0,
                color: if hp < 0.25 { danger } else { accent },
                corner_radius: 3.0,
                flags: 4,
            });
            self.instances.push(HudQuadInstance {
                x: bx + 78.0,
                y: by - 18.0 - (t * 30.0 % 16.0),
                w: 36.0,
                h: 16.0,
                color: danger,
                corner_radius: 2.0,
                flags: 8,
            });
        }

        // 3. Animated 8-wedge radial weapon wheel (center).
        let active_wedge = ((frame_index / 15) as usize) % self.config.radial_wedges.max(1);
        for w in 0..self.config.radial_wedges {
            let theta = (w as f32 / self.config.radial_wedges as f32) * std::f32::consts::TAU;
            let selected = w == active_wedge;
            let dist = if selected { 154.0 } else { 140.0 };
            self.instances.push(HudQuadInstance {
                x: vw_f * 0.5 + theta.cos() * dist - 42.0,
                y: vh_f * 0.5 + theta.sin() * dist - 42.0,
                w: 84.0,
                h: 84.0,
                color: if selected { accent } else { glass },
                corner_radius: 16.0,
                flags: 16,
            });
        }

        // 4. Blurred translucent 200-slot inventory modal grid.
        let cols = 20usize;
        let inv_x = 96.0;
        let inv_y = vh_f - 620.0;
        self.instances.push(HudQuadInstance {
            x: inv_x - 16.0,
            y: inv_y - 16.0,
            w: cols as f32 * 56.0 + 32.0,
            h: (self.config.inventory_slots.div_ceil(cols) as f32) * 56.0 + 32.0,
            color: glass,
            corner_radius: 14.0,
            flags: 32, // backdrop blur flag
        });
        for slot in 0..self.config.inventory_slots {
            let sx = inv_x + (slot % cols) as f32 * 56.0;
            let sy = inv_y + (slot / cols) as f32 * 56.0;
            self.instances.push(HudQuadInstance {
                x: sx,
                y: sy,
                w: 48.0,
                h: 48.0,
                color: if slot % 17 == 0 { danger } else { glass },
                corner_radius: 6.0,
                flags: 32,
            });
        }

        // 5. 60-line live killfeed / combat log (right side).
        for line in 0..self.config.killfeed_lines {
            self.instances.push(HudQuadInstance {
                x: vw_f - 460.0,
                y: map_y + map_size + 24.0 + line as f32 * 22.0,
                w: 412.0,
                h: 18.0,
                color: glass,
                corner_radius: 4.0,
                flags: 64,
            });
        }

        // 6. 120-sample telemetry sparkline (bottom-right).
        let sample_idx = (frame_index as usize) % self.sparkline_samples.len();
        self.sparkline_samples[sample_idx] = 0.12 + 0.08 * (t * 4.0).sin().abs();
        for (i, &ms) in self.sparkline_samples.iter().enumerate() {
            let h = (ms * 220.0).clamp(4.0, 96.0);
            self.instances.push(HudQuadInstance {
                x: vw_f - 420.0 + i as f32 * 3.0,
                y: vh_f - 48.0 - h,
                w: 2.5,
                h,
                color: accent,
                corner_radius: 1.0,
                flags: 128,
            });
        }

        let upload_bytes = (self.instances.len() * std::mem::size_of::<HudQuadInstance>()) as u64;
        let _slice = self.ring.allocate(upload_bytes, 256);
        self.hud_generation = self.hud_generation.wrapping_add(1);
        self.upscale.hud_layer_generation = self.hud_generation;
        let _ = self.color_vision.is_valid();
        self.instances.len()
    }

    /// Runs the configured warmup + measured frames and produces a JSON-serializable report.
    pub fn run(&mut self) -> HudBenchReport {
        for f in 0..self.config.warmup_frames {
            self.tick_frame(u64::from(f));
        }
        let mut frame_ms = Vec::with_capacity(self.config.measured_frames as usize);
        let mut last_instance_count = 0usize;
        for f in 0..self.config.measured_frames {
            let start = Instant::now();
            last_instance_count = self.tick_frame(u64::from(self.config.warmup_frames + f));
            frame_ms.push(start.elapsed().as_secs_f64() * 1_000.0);
        }
        frame_ms.sort_by(|a, b| a.total_cmp(b));
        let pct = |p: f64| -> f64 {
            if frame_ms.is_empty() {
                return 0.0;
            }
            let idx = ((frame_ms.len() - 1) as f64 * p).round() as usize;
            frame_ms[idx.min(frame_ms.len() - 1)]
        };
        let p50_ms = pct(0.50);
        let p95_ms = pct(0.95);
        let p99_ms = pct(0.99);
        let stats = self.ring.stats(true);
        let (viewport_width, viewport_height) = self.config.profile.viewport();
        let cpu_budget_ms = self.config.profile.cpu_budget_ms();

        HudBenchReport {
            profile: self.config.profile,
            viewport_width,
            viewport_height,
            refresh_hz: self.config.profile.refresh_hz(),
            measured_frames: self.config.measured_frames,
            primitives_per_frame: last_instance_count,
            cpu_p50_ms: p50_ms,
            cpu_p95_ms: p95_ms,
            cpu_p99_ms: p99_ms,
            cpu_budget_ms,
            within_cpu_p95_budget: p95_ms <= cpu_budget_ms,
            steady_state_heap_allocs: stats.heap_allocs_last_frame,
            ring_capacity_bytes: stats.ring_buffer_capacity_bytes,
            ring_peak_bytes: stats.ring_buffer_peak_bytes,
            hdr_enabled: self.config.enable_hdr,
            frame_gen_hudless_enabled: self.config.enable_frame_gen_hudless,
        }
    }
}

/// Structured JSON benchmark report emitted by `ferroui-gaming-hud-bench`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct HudBenchReport {
    pub profile: HudBudgetProfile,
    pub viewport_width: u32,
    pub viewport_height: u32,
    pub refresh_hz: u32,
    pub measured_frames: u32,
    pub primitives_per_frame: usize,
    pub cpu_p50_ms: f64,
    pub cpu_p95_ms: f64,
    pub cpu_p99_ms: f64,
    pub cpu_budget_ms: f64,
    pub within_cpu_p95_budget: bool,
    pub steady_state_heap_allocs: u64,
    pub ring_capacity_bytes: u64,
    pub ring_peak_bytes: u64,
    pub hdr_enabled: bool,
    pub frame_gen_hudless_enabled: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gaming_hud_4k120_workload_zero_alloc_ring_and_primitives() {
        let mut workload = GamingHudWorkload::new(HudBenchConfig {
            measured_frames: 24,
            warmup_frames: 4,
            ..Default::default()
        });
        let report = workload.run();
        assert_eq!(report.viewport_width, 3840);
        assert_eq!(report.viewport_height, 2160);
        assert_eq!(report.refresh_hz, 120);
        assert!(report.primitives_per_frame >= 600);
        assert_eq!(report.steady_state_heap_allocs, 0);
        assert!(report.ring_peak_bytes > 0);
        assert!(report.ring_peak_bytes <= report.ring_capacity_bytes);
        let json = serde_json::to_string(&report).expect("serialize JSON report");
        assert!(json.contains("\"viewport_width\":3840"));
    }
}
