//! Terminal, Markdown, JSON, and self-contained interactive HTML/SVG benchmark report generators.

use crate::scenarios::{ScenarioResult, ALL_SCENARIOS};
use std::fmt::Write as _;

pub fn print_terminal_summary(results: &[ScenarioResult]) {
    println!();
    println!("==============================================================================================================");
    println!("  FERROUI vs GPUI — VIRTUALIZED IMAGE MEMORY, LATENCY & QUALITY BENCHMARK SUMMARY");
    println!("==============================================================================================================");

    for &scenario_id in ALL_SCENARIOS {
        let rows: Vec<&ScenarioResult> = results.iter().filter(|r| r.scenario_id == scenario_id).collect();
        if rows.is_empty() {
            continue;
        }
        let title = &rows[0].scenario_title;
        let gpui_ref = rows
            .iter()
            .find(|r| r.backend_id == "gpui-lru-64m")
            .or_else(|| rows.iter().find(|r| r.is_gpui));
        let gpui_peak = gpui_ref.map(|r| r.peak_delta.phys_mib).unwrap_or(0.0);

        println!();
        println!(">> {title}");
        println!(
            "  {:<36} | {:>8} | {:>8} | {:>8} | {:>8} | {:>7} | {:>7} | {:>7} | {:>7} | {:>8}",
            "Backend", "Peak MiB", "Steady", "Idle", "Close", "vs GPUI", "p50 ms", "p95 ms", "p99 ms", "Drift"
        );
        println!("  {}", "-".repeat(126));
        for r in &rows {
            let ratio_str = if gpui_peak > 0.1 && !r.is_gpui {
                format!("{:.2}x", r.peak_delta.phys_mib / gpui_peak)
            } else if r.is_gpui {
                "ref".to_string()
            } else {
                "-".to_string()
            };
            println!(
                "  {:<36} | {:>8.1} | {:>8.1} | {:>8.1} | {:>8.1} | {:>7} | {:>7.2} | {:>7.2} | {:>7.2} | {:>+7.2}ms",
                r.backend_name,
                r.peak_delta.phys_mib,
                r.steady_delta.phys_mib,
                r.post_idle_delta.phys_mib,
                r.post_close_delta.phys_mib,
                ratio_str,
                r.latency.p50_ms,
                r.latency.p95_ms,
                r.latency.p99_ms,
                r.latency.drift_ms,
            );
            if r.quality.decode_psnr_db.is_some()
                || r.quality.atlas_edge_bleed_max_err.is_some()
                || r.quality.writeable_mutation_verified.is_some()
            {
                println!(
                    "    Quality: PSNR={} | SSIM={} | EdgeBleedErr={} | WriteableRefresh={}",
                    r.quality.decode_psnr_db.map(|v| format!("{v:.2} dB")).unwrap_or_else(|| "-".into()),
                    r.quality.decode_ssim.map(|v| format!("{v:.4}")).unwrap_or_else(|| "-".into()),
                    r.quality.atlas_edge_bleed_max_err.map(|v| format!("{v}/255")).unwrap_or_else(|| "-".into()),
                    r.quality.writeable_mutation_verified.map(|v| if v { "PASS" } else { "FAIL" }).unwrap_or("-"),
                );
            }
        }
    }
    println!();
}

pub fn render_markdown(results: &[ScenarioResult], platform_label: &str) -> String {
    let mut out = String::new();
    let _ = writeln!(out, "# FerroUI vs GPUI — Virtualized Image Memory & Performance Benchmark\n");
    let _ = writeln!(out, "- **Platform**: `{platform_label}`");
    let _ = writeln!(out, "- **Isolation**: One fresh child process per `(backend, scenario)` so OS allocators & GPU heaps never contaminate across runs.");
    let _ = writeln!(out, "- **Memory metric**: Physical delta above post-warmup baseline (`PSS` on Linux `/proc/self/smaps_rollup`, `phys_footprint` + `MTLDevice.currentAllocatedSize` on macOS, `PrivateUsage` on Windows).\n");

    for &scenario_id in ALL_SCENARIOS {
        let rows: Vec<&ScenarioResult> = results.iter().filter(|r| r.scenario_id == scenario_id).collect();
        if rows.is_empty() {
            continue;
        }
        let gpui_ref = rows
            .iter()
            .find(|r| r.backend_id == "gpui-lru-64m")
            .or_else(|| rows.iter().find(|r| r.is_gpui));
        let gpui_peak = gpui_ref.map(|r| r.peak_delta.phys_mib).unwrap_or(0.0);

        let _ = writeln!(out, "## {}\n", rows[0].scenario_title);
        let _ = writeln!(out, "_{}_\n", rows[0].notes);
        let _ = writeln!(
            out,
            "| Backend | Peak Δ Phys (MiB) | Steady Δ (MiB) | Post-Idle Δ (MiB) | Post-Close Δ (MiB) | Post-Trim Δ (MiB) | Peak vs GPUI-64M | p50 (ms) | p95 (ms) | p99 (ms) | max (ms) | Drift |"
        );
        let _ = writeln!(
            out,
            "|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|"
        );
        for r in &rows {
            let ratio = if gpui_peak > 0.1 && !r.is_gpui {
                format!("{:.2}x", r.peak_delta.phys_mib / gpui_peak)
            } else if r.is_gpui {
                "ref".to_string()
            } else {
                "-".to_string()
            };
            let _ = writeln!(
                out,
                "| {} | {:.2} | {:.2} | {:.2} | {:.2} | {:.2} | {} | {:.2} | {:.2} | {:.2} | {:.2} | {:+.2} ms ({:+.1}%) |",
                r.backend_name,
                r.peak_delta.phys_mib,
                r.steady_delta.phys_mib,
                r.post_idle_delta.phys_mib,
                r.post_close_delta.phys_mib,
                r.post_trim_delta.phys_mib,
                ratio,
                r.latency.p50_ms,
                r.latency.p95_ms,
                r.latency.p99_ms,
                r.latency.max_ms,
                r.latency.drift_ms,
                r.latency.drift_pct,
            );
        }
        if rows.iter().any(|r| {
            r.quality.decode_psnr_db.is_some()
                || r.quality.atlas_edge_bleed_max_err.is_some()
                || r.quality.writeable_mutation_verified.is_some()
        }) {
            let _ = writeln!(out, "\n| Backend | Decode PSNR (dB) | Decode SSIM | Atlas Edge-Bleed Max Err | WriteableBitmap Refresh |");
            let _ = writeln!(out, "|---|---:|---:|---:|---|");
            for r in &rows {
                let _ = writeln!(
                    out,
                    "| {} | {} | {} | {} | {} |",
                    r.backend_name,
                    r.quality.decode_psnr_db.map(|v| format!("{v:.2}")).unwrap_or_else(|| "-".into()),
                    r.quality.decode_ssim.map(|v| format!("{v:.4}")).unwrap_or_else(|| "-".into()),
                    r.quality.atlas_edge_bleed_max_err.map(|v| format!("{v}/255")).unwrap_or_else(|| "-".into()),
                    r.quality.writeable_mutation_verified.map(|v| if v { "PASS" } else { "FAIL" }).unwrap_or("-"),
                );
            }
        }
        let _ = writeln!(out);
    }
    out
}

/// Generates a self-contained interactive HTML + inline SVG visual dashboard comparing every
/// FerroUI backend against GPUI across all scenarios (zero external CDN or JS dependencies).
pub fn render_html_dashboard(results: &[ScenarioResult], platform_label: &str) -> String {
    let mut html = String::new();
    let _ = writeln!(
        html,
        r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8" />
<meta name="viewport" content="width=device-width, initial-scale=1" />
<title>FerroUI vs GPUI — Virtualized Image Memory Benchmark</title>
<style>
  :root {{ --bg:#0d1117; --card:#161b22; --border:#30363d; --fg:#e6edf3; --muted:#8b949e; --ferro:#3fb950; --ferro2:#58a6ff; --gpui:#f85149; --gpui2:#d29922; }}
  body {{ margin:0; padding:28px; background:var(--bg); color:var(--fg); font:14px/1.5 -apple-system,BlinkMacSystemFont,"Segoe UI",Roboto,sans-serif; }}
  h1 {{ margin:0 0 6px; font-size:24px; }}
  .sub {{ color:var(--muted); margin-bottom:24px; }}
  .card {{ background:var(--card); border:1px solid var(--border); border-radius:12px; padding:18px 20px; margin-bottom:20px; }}
  .card h2 {{ margin:0 0 4px; font-size:17px; }}
  .card p {{ margin:0 0 14px; color:var(--muted); font-size:13px; }}
  table {{ width:100%; border-collapse:collapse; font-variant-numeric:tabular-nums; margin-top:12px; font-size:13px; }}
  th, td {{ padding:7px 10px; border-bottom:1px solid var(--border); text-align:right; }}
  th:first-child, td:first-child {{ text-align:left; }}
  th {{ color:var(--muted); font-weight:600; }}
  .badge {{ display:inline-block; padding:2px 7px; border-radius:999px; font-size:11px; font-weight:600; }}
  .b-ferro {{ background:rgba(63,185,80,.18); color:var(--ferro); }}
  .b-gpui {{ background:rgba(248,81,73,.18); color:var(--gpui); }}
  svg {{ width:100%; height:auto; display:block; }}
</style>
</head>
<body>
<h1>FerroUI vs GPUI — Virtualized Image Memory &amp; Performance Dashboard</h1>
<div class="sub">Platform: <code>{platform_label}</code> · Process-isolated runs · VT-S3-FIFO + 2D ShelfAtlas + Cold QOI/Encoded Backing vs GPUI</div>
"#
    );

    for &scenario_id in ALL_SCENARIOS {
        let rows: Vec<&ScenarioResult> = results.iter().filter(|r| r.scenario_id == scenario_id).collect();
        if rows.is_empty() {
            continue;
        }
        let max_peak = rows
            .iter()
            .map(|r| r.peak_delta.phys_mib)
            .fold(1.0f64, f64::max);

        let _ = writeln!(html, "<div class=\"card\">");
        let _ = writeln!(html, "<h2>{}</h2>", rows[0].scenario_title);
        let _ = writeln!(html, "<p>{}</p>", rows[0].notes);

        // Inline SVG horizontal bar chart for Peak & Steady Physical Memory Delta.
        let row_h = 30usize;
        let svg_h = rows.len() * row_h + 28;
        let _ = writeln!(
            html,
            "<svg viewBox=\"0 0 920 {svg_h}\" xmlns=\"http://www.w3.org/2000/svg\">"
        );
        for (i, r) in rows.iter().enumerate() {
            let y = 12 + i * row_h;
            let bar_peak = ((r.peak_delta.phys_mib / max_peak) * 520.0).max(2.0);
            let bar_steady = ((r.steady_delta.phys_mib / max_peak) * 520.0).max(1.0);
            let fill_peak = if r.is_gpui { "#f85149" } else { "#58a6ff" };
            let fill_steady = if r.is_gpui { "#d29922" } else { "#3fb950" };
            let _ = writeln!(
                html,
                "<text x=\"4\" y=\"{}\" fill=\"#e6edf3\" font-size=\"12\">{}</text>",
                y + 15,
                r.backend_name
            );
            let _ = writeln!(
                html,
                "<rect x=\"290\" y=\"{}\" width=\"{bar_peak:.1}\" height=\"10\" rx=\"3\" fill=\"{fill_peak}\" opacity=\"0.85\"/>",
                y + 2
            );
            let _ = writeln!(
                html,
                "<rect x=\"290\" y=\"{}\" width=\"{bar_steady:.1}\" height=\"8\" rx=\"3\" fill=\"{fill_steady}\"/>",
                y + 14
            );
            let _ = writeln!(
                html,
                "<text x=\"{:.1}\" y=\"{}\" fill=\"#8b949e\" font-size=\"11\">peak {:.1} / steady {:.1} MiB</text>",
                298.0 + bar_peak.max(bar_steady),
                y + 14,
                r.peak_delta.phys_mib,
                r.steady_delta.phys_mib
            );
        }
        let _ = writeln!(html, "</svg>");

        let _ = writeln!(
            html,
            "<table><thead><tr><th>Backend</th><th>Peak Δ (MiB)</th><th>Steady Δ</th><th>Post-Idle Δ</th><th>Post-Close Δ</th><th>p50 (ms)</th><th>p95 (ms)</th><th>p99 (ms)</th><th>Drift</th></tr></thead><tbody>"
        );
        for r in &rows {
            let badge = if r.is_gpui {
                "<span class=\"badge b-gpui\">GPUI</span>"
            } else {
                "<span class=\"badge b-ferro\">FerroUI</span>"
            };
            let _ = writeln!(
                html,
                "<tr><td>{badge} {}</td><td>{:.2}</td><td>{:.2}</td><td>{:.2}</td><td>{:.2}</td><td>{:.2}</td><td>{:.2}</td><td>{:.2}</td><td>{:+.2} ms</td></tr>",
                r.backend_name,
                r.peak_delta.phys_mib,
                r.steady_delta.phys_mib,
                r.post_idle_delta.phys_mib,
                r.post_close_delta.phys_mib,
                r.latency.p50_ms,
                r.latency.p95_ms,
                r.latency.p99_ms,
                r.latency.drift_ms,
            );
        }
        let _ = writeln!(html, "</tbody></table></div>");
    }

    let _ = writeln!(html, "</body></html>");
    html
}
