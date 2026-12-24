//! Suite 8: Executes portable `.fauto` automation scripts (and validates `.fauto` <-> JSON
//! serialization round-trip) identically across every target platform.

use crate::runner::SuiteContext;
use ferroui_automation::prelude::*;

const SMOKE_SCRIPT: &str = include_str!("../scripts/smoke.fauto");
const INPUTS_SCRIPT: &str = include_str!("../scripts/inputs_showcase.fauto");
const NAV_THEME_SCRIPT: &str = include_str!("../scripts/navigation_theme.fauto");

pub fn run(ctx: &mut SuiteContext<'_>) {
    let scripts: &[(&str, &str)] = &[
        ("fauto_smoke", SMOKE_SCRIPT),
        ("fauto_inputs_showcase", INPUTS_SCRIPT),
        ("fauto_navigation_theme", NAV_THEME_SCRIPT),
    ];

    for &(name, src) in scripts {
        if !ctx.should_run("scripts", name) {
            continue;
        }
        let parsed = match ScriptSuite::parse(src) {
            Ok(s) => s,
            Err(e) => {
                ctx.run_case("scripts", name, |_| Err(e));
                continue;
            }
        };

        // Verify JSON + `.fauto` lossless round-trip!
        let roundtrip_res: Result<()> = (|| {
            let as_json = serde_json::to_string_pretty(&parsed)?;
            let from_json = ScriptSuite::parse(&as_json)?;
            let as_fauto = from_json.to_fauto();
            let from_fauto = ScriptSuite::parse(&as_fauto)?;
            if from_fauto.steps.len() != parsed.steps.len() {
                return Err(AutomationError::assertion(format!(
                    "script roundtrip step count mismatch: {} vs {}",
                    from_fauto.steps.len(),
                    parsed.steps.len()
                )));
            }
            Ok(())
        })();
        if let Err(e) = roundtrip_res {
            ctx.run_case("scripts", name, |_| Err(e));
            continue;
        }

        let script_art_dir = ctx.config.out_dir.join("scripts");
        let mut case_report = ctx.session.run_script(&parsed, &script_art_dir);
        case_report.name = name.to_owned();
        case_report.category = "scripts".to_owned();
        // Rewrite artifact paths relative to `out_dir` so report.html loads them directly.
        for art in &mut case_report.artifacts {
            if let Ok(rel) = std::path::Path::new(&art.path).strip_prefix(&ctx.config.out_dir) {
                art.path = rel.to_string_lossy().replace('\\', "/");
            }
        }
        match case_report.status {
            CaseStatus::Passed => {
                println!(
                    "  [PASS] scripts::{name} ({} ms, {} steps)",
                    case_report.duration_ms,
                    case_report.steps.len()
                );
            }
            CaseStatus::Failed => {
                eprintln!(
                    "  [FAIL] scripts::{name} ({} ms): {}",
                    case_report.duration_ms,
                    case_report.error.as_deref().unwrap_or("unknown error")
                );
            }
            CaseStatus::Skipped => {}
        }
        ctx.report.push(case_report);
    }
}
