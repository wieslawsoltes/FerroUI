//! Suite 9: Exhaustive ALL-Pages Sweep — discovers EVERY SINGLE PAGE registered in ControlCatalog
//! via `catalog.list_pages`, navigates to each page, renders frames, verifies non-blank output,
//! runs FerroUI's visual/layout/contrast audit, performs safe interactive probing (scroll + hover
//! + focus), and builds an annotated highlight video across all sections.

use crate::runner::{sanitize_filename, SuiteContext};
use ferroui_automation::prelude::*;

pub fn run(ctx: &mut SuiteContext<'_>) {
    let mut pages = match ctx.list_catalog_pages() {
        Ok(list) => list,
        Err(err) => {
            ctx.run_case("sweep", "discover_catalog_pages", |_| Err(err));
            return;
        }
    };
    // On browser mode, run 3D WebGL2 pages last in the sweep so headless SwiftShader context
    // quirks cannot affect screenshots of subsequent 2D sections.
    if ctx.config.mode == "browser" {
        pages.sort_by_key(|p| usize::from(p.section == "3D"));
    }

    let total = match ctx.config.max_pages {
        Some(limit) => pages.len().min(limit),
        None => pages.len(),
    };
    println!(
        "  Discovered {} ControlCatalog pages (visiting {total})...",
        pages.len()
    );

    // Pick ~24 evenly spaced frames across the full sweep to add to the highlight APNG tour so
    // the video stays crisp, informative, and compact while showcasing every catalog section.
    let video_stride = (total / 24).max(1);
    let mut last_section = String::new();

    for (idx, page) in pages.iter().take(total).enumerate() {
        let case_name = format!(
            "page_{:03}_{}",
            idx + 1,
            sanitize_filename(&page.header)
        );
        let section_changed = page.section != last_section;
        if section_changed {
            last_section = page.section.clone();
        }
        let capture_to_video = section_changed || (idx % video_stride == 0) || idx + 1 == total;
        let section = page.section.clone();
        let header = page.header.clone();

        let prev_passed = ctx.report.passed_count();
        ctx.run_case("sweep", &case_name, |c| {
            c.navigate(&header)?;

            // Confirm liveness & run visual/layout audit.
            let audit = c.record_visual_audit()?;
            if audit.inspected_nodes == 0 {
                return Err(AutomationError::assertion(format!(
                    "page '{header}' rendered 0 visual nodes"
                )));
            }

            // Safe interactive probe: hover content center, scroll wheel slightly, and pump.
            c.step("Safe hover + scroll probe", |s| {
                let wins = s.windows()?;
                if let Some(w) = wins.first() {
                    let probe = PointF::new(w.bounds.width * 0.62, w.bounds.height * 0.55);
                    let _ = s.mouse().move_to(probe.x, probe.y).wheel_at(probe, 0.0, -90.0).perform();
                    let _ = s.mouse().wheel_at(probe, 0.0, 90.0).perform();
                }
                Ok(())
            })?;

            // Capture screenshot & assert non-blank rendering.
            // Save a showcase PNG for the first page of each section so the HTML report has a
            // complete visual gallery of all 14+ sections without filling disk with 170 raw PNGs.
            let save_stem = if section_changed {
                Some(format!("sweep_{:03}_{}", idx + 1, sanitize_filename(&header)))
            } else {
                None
            };
            c.capture_and_verify(
                save_stem.as_deref(),
                &format!("[{}/{}] {} › {}", idx + 1, total, section, header),
                2,
            )?;

            if capture_to_video {
                c.record_video_frame(
                    format!("[{}/{}] {} > {}", idx + 1, total, section, header),
                    280,
                );
            }
            Ok(())
        });

        if ctx.report.passed_count() > prev_passed {
            ctx.pages_verified += 1;
        }
    }
}
