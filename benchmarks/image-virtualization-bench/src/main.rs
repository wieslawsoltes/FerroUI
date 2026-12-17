//! Process-isolated CLI runner for the FerroUI vs GPUI Virtualized Image Benchmark Suite.

mod engine;
mod ferroui_target;
mod gpui_target;
mod memory;
mod quality;
mod report;
mod scenarios;
mod synth;

use crate::engine::BenchEngine;
use crate::scenarios::{run_scenario, BenchScale, ScenarioResult, ALL_SCENARIOS};
use std::process::Command;

const JSON_SENTINEL: &str = "__FERROUI_IMG_BENCH_JSON__:";

fn default_backends() -> Vec<String> {
    let mut list = Vec::new();
    #[cfg(feature = "progpu")]
    list.push("progpu".into());
    #[cfg(feature = "progpu-rust")]
    list.push("progpu-rust".into());
    #[cfg(all(feature = "skia", any(target_os = "macos", feature = "skia-graphite-vulkan")))]
    list.push("skia-graphite".into());
    #[cfg(all(feature = "skia", any(target_os = "linux", windows)))]
    list.push("skia-ganesh".into());
    #[cfg(feature = "skia")]
    list.push("skia-raster".into());
    #[cfg(feature = "vello")]
    {
        list.push("vello-hybrid".into());
        list.push("vello-gpu".into());
        list.push("vello-cpu".into());
    }
    #[cfg(feature = "gpui-model")]
    {
        list.push("gpui-lru-64m".into());
        list.push("gpui-retain-all".into());
    }
    list
}

fn create_engine(backend: &str) -> Result<Box<dyn BenchEngine>, String> {
    if backend.starts_with("gpui-") {
        gpui_target::try_new_gpui(backend)
    } else {
        Ok(Box::new(ferroui_target::FerroUiEngine::try_new(backend)?))
    }
}

fn run_child(backend: &str, scenario: &str, scale: BenchScale) {
    let mut engine = match create_engine(backend) {
        Ok(e) => e,
        Err(reason) => {
            eprintln!("[skip] {backend} / {scenario}: {reason}");
            std::process::exit(2);
        }
    };
    let result = match run_scenario(&mut *engine, scenario, scale) {
        Ok(r) => r,
        Err(err) => {
            eprintln!("[error] {backend} / {scenario}: {err}");
            engine.dispose_all();
            std::process::exit(1);
        }
    };
    engine.dispose_all();
    let json = serde_json::to_string(&result).expect("serialize ScenarioResult");
    println!("{JSON_SENTINEL}{json}");
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let mut backends: Option<Vec<String>> = None;
    let mut scenarios_filter: Option<Vec<String>> = None;
    let mut scale = BenchScale::Quick;
    let mut json_out: Option<String> = None;
    let mut md_out: Option<String> = None;
    let mut html_out: Option<String> = None;
    let mut child_mode: Option<(String, String)> = None;

    let mut i = 1usize;
    while i < args.len() {
        match args[i].as_str() {
            "--child" if i + 2 < args.len() => {
                child_mode = Some((args[i + 1].clone(), args[i + 2].clone()));
                i += 3;
            }
            "--backends" if i + 1 < args.len() => {
                backends = Some(args[i + 1].split(',').map(|s| s.trim().to_string()).collect());
                i += 2;
            }
            "--scenarios" if i + 1 < args.len() => {
                scenarios_filter = Some(args[i + 1].split(',').map(|s| s.trim().to_string()).collect());
                i += 2;
            }
            "--scale" if i + 1 < args.len() => {
                scale = match args[i + 1].as_str() {
                    "full" => BenchScale::Full,
                    _ => BenchScale::Quick,
                };
                i += 2;
            }
            "--json" if i + 1 < args.len() => {
                json_out = Some(args[i + 1].clone());
                i += 2;
            }
            "--markdown" if i + 1 < args.len() => {
                md_out = Some(args[i + 1].clone());
                i += 2;
            }
            "--html" if i + 1 < args.len() => {
                html_out = Some(args[i + 1].clone());
                i += 2;
            }
            "--help" | "-h" => {
                println!(
                    "Usage: ferroui-image-virtualization-bench [--backends a,b] [--scenarios s1,s2] [--scale quick|full] [--json out.json] [--markdown out.md] [--html out.html]"
                );
                return;
            }
            other => {
                eprintln!("Unknown argument: {other}");
                std::process::exit(1);
            }
        }
    }

    if let Some((backend, scenario)) = child_mode {
        run_child(&backend, &scenario, scale);
        return;
    }

    let backends = backends.unwrap_or_else(default_backends);
    let scenarios: Vec<String> = scenarios_filter
        .unwrap_or_else(|| ALL_SCENARIOS.iter().map(|s| (*s).to_string()).collect());
    let scale_arg = match scale {
        BenchScale::Quick => "quick",
        BenchScale::Full => "full",
    };

    let exe = std::env::current_exe().expect("current_exe");
    let mut results: Vec<ScenarioResult> = Vec::new();

    for scenario in &scenarios {
        for backend in &backends {
            eprint!("Running [{backend:<16}] x [{scenario:<28}] ({scale_arg}) ... ");
            let output = Command::new(&exe)
                .args(["--child", backend, scenario, "--scale", scale_arg])
                .output()
                .expect("spawn child benchmark process");
            if output.status.code() == Some(2) {
                let stderr = String::from_utf8_lossy(&output.stderr);
                eprintln!("SKIPPED ({})", stderr.trim());
                continue;
            }
            if !output.status.success() {
                let stderr = String::from_utf8_lossy(&output.stderr);
                eprintln!("FAILED (exit {:?}): {}", output.status.code(), stderr.trim());
                continue;
            }
            let stdout = String::from_utf8_lossy(&output.stdout);
            if let Some(line) = stdout.lines().find_map(|l| l.strip_prefix(JSON_SENTINEL)) {
                if let Ok(parsed) = serde_json::from_str::<ScenarioResult>(line) {
                    eprintln!(
                        "peak={:.1} MiB | steady={:.1} MiB | p50={:.2}ms | p95={:.2}ms",
                        parsed.peak_delta.phys_mib,
                        parsed.steady_delta.phys_mib,
                        parsed.latency.p50_ms,
                        parsed.latency.p95_ms
                    );
                    results.push(parsed);
                    continue;
                }
            }
            eprintln!("NO RESULT PARSED");
        }
    }

    let platform_label = format!("{}-{}", std::env::consts::OS, std::env::consts::ARCH);
    report::print_terminal_summary(&results);

    let write_file = |path: &str, content: &str, kind: &str| {
        if let Some(parent) = std::path::Path::new(path).parent() {
            if !parent.as_os_str().is_empty() {
                let _ = std::fs::create_dir_all(parent);
            }
        }
        std::fs::write(path, content).unwrap_or_else(|e| panic!("write {kind} ({path}): {e}"));
        eprintln!("Wrote {kind} report -> {path}");
    };
    if let Some(path) = json_out {
        let json = serde_json::to_string_pretty(&results).expect("pretty json");
        write_file(&path, &json, "JSON");
    }
    if let Some(path) = md_out {
        let md = report::render_markdown(&results, &platform_label);
        write_file(&path, &md, "Markdown");
    }
    if let Some(path) = html_out {
        let html = report::render_html_dashboard(&results, &platform_label);
        write_file(&path, &html, "HTML dashboard");
    }
}
