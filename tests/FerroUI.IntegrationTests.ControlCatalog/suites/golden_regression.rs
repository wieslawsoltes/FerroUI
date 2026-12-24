//! Suite 13: State-of-the-Art Golden Visual Regression Testing Suite.
//!
//! Captures key ControlCatalog surfaces (Home, Buttons Light & Dark, CartesianChart, Viewport3D,
//! and an element-cropped `#DemoButton` golden), evaluates them with YIQ perceptual distance,
//! Vysniauskas anti-aliasing edge detection, 8x8 SSIM, selector-driven dynamic masking, and
//! produces:
//! - `golden_results.json`
//! - `golden_report.html` (4-mode interactive Review Workbench: Side-by-Side, Wipe Slider, Onion-Skin, Blink)
//! - `golden_summary.md` (GitHub Actions Step Summary Markdown)
//! - `manifest.json` (SHA-256 baseline integrity manifest)

use crate::runner::SuiteContext;
use ferroui_automation::golden::{GoldenMode, GoldenOptions, GoldenSuite};
use ferroui_automation::prelude::*;
use std::path::PathBuf;

pub fn run(ctx: &mut SuiteContext<'_>, baselines_dir: Option<PathBuf>, mode: GoldenMode) {
    println!("\n=== 13. Golden Visual Regression Suite ({mode:?}) ===");
    let base_dir = baselines_dir.unwrap_or_else(|| ctx.config.out_dir.join("golden_baselines"));
    let mut golden = GoldenSuite::new(
        &base_dir,
        &ctx.config.out_dir,
        &ctx.config.platform_label,
        mode,
    );

    let default_opts = GoldenOptions::default()
        .color_threshold(0.10)
        .max_mismatch_ratio(0.005)
        .min_ssim(0.985)
        .ignore_antialiasing(true);

    // 1. Home page golden (with SearchBox masked in case caret blinks)
    ctx.run_case("golden", "home_light_golden", |c| {
        c.navigate("Home")?;
        let _ = c
            .session
            .assert_golden(
                &mut golden,
                "home_light",
                default_opts.clone().theme("light"),
                &[by::id("SearchBox")],
            )?;
        Ok(())
    });

    // 2. Buttons page + Element-cropped `#DemoButton` golden
    ctx.run_case("golden", "buttons_page_and_element_golden", |c| {
        c.navigate("Buttons")?;
        let _ = c.session.assert_golden(
            &mut golden,
            "buttons_light",
            default_opts.clone().theme("light"),
            &[],
        )?;
        let _ = c.session.assert_element_golden(
            &mut golden,
            by::id("DemoButton"),
            "element_demo_button",
            default_opts.clone().theme("light"),
        )?;
        Ok(())
    });

    // 3. CartesianChart data-visualization golden
    ctx.run_case("golden", "cartesian_chart_golden", |c| {
        c.navigate("CartesianChart")?;
        let _ = c.session.assert_golden(
            &mut golden,
            "cartesian_chart",
            default_opts.clone().theme("light"),
            &[],
        )?;
        Ok(())
    });

    // 4. Viewport3D GPU/CPU 3D golden
    ctx.run_case("golden", "viewport3d_golden", |c| {
        c.navigate("Viewport3D")?;
        let _ = c.session.assert_golden(
            &mut golden,
            "viewport3d",
            default_opts.clone().theme("light"),
            &[],
        )?;
        Ok(())
    });

    match golden.finish() {
        Ok(rep) => {
            println!(
                "  [GOLDEN] {} passed/created, {} failed -> {}/golden_report.html",
                rep.passed_count(),
                rep.failed_count(),
                ctx.config.out_dir.display()
            );
            // Append to GitHub Actions Step Summary automatically when running in CI.
            if let Ok(summary_path) = std::env::var("GITHUB_STEP_SUMMARY") {
                if let Ok(mut f) = std::fs::OpenOptions::new()
                    .create(true)
                    .append(true)
                    .open(summary_path)
                {
                    let _ = std::io::Write::write_all(&mut f, rep.to_github_markdown().as_bytes());
                }
            }
        }
        Err(e) => {
            eprintln!("  [WARN] failed writing golden report: {e}");
        }
    }
}
