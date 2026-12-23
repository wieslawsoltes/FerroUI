//! Shared test harness, navigation helpers, screenshot/video recording helpers, and reporting
//! context for the cross-platform ControlCatalog integration suite.

use ferroui_automation::prelude::*;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

#[derive(Clone, Debug)]
pub struct SuiteConfig {
    pub platform_label: String,
    pub mode: String,
    pub out_dir: PathBuf,
    pub filter: Option<String>,
    pub all_pages: bool,
    pub max_pages: Option<usize>,
    pub record_video: bool,
    pub os_checks: bool,
    pub allow_resize: bool,
    pub settle_delay: Duration,
}

#[derive(Clone, Debug)]
pub struct CatalogPageEntry {
    pub section: String,
    pub header: String,
}

pub struct SuiteContext<'a> {
    pub session: &'a mut Session,
    pub config: &'a SuiteConfig,
    pub report: TestReport,
    pub video_frames_captured: usize,
    pub pages_verified: usize,
    pub total_pages_discovered: usize,
    pub total_visual_findings: usize,
}

impl<'a> SuiteContext<'a> {
    pub fn new(session: &'a mut Session, config: &'a SuiteConfig) -> Self {
        let report = TestReport::new(
            "FerroUI ControlCatalog Comprehensive Integration Suite",
            &config.platform_label,
            session.driver_name(),
        );
        Self {
            session,
            config,
            report,
            video_frames_captured: 0,
            pages_verified: 0,
            total_pages_discovered: 0,
            total_visual_findings: 0,
        }
    }

    pub fn should_run(&self, category: &str, name: &str) -> bool {
        let Some(ref filter) = self.config.filter else {
            return true;
        };
        let needle = filter.to_ascii_lowercase();
        name.to_ascii_lowercase().contains(&needle) || category.to_ascii_lowercase().contains(&needle)
    }

    /// Executes a named test case, recording timing, steps, artifacts, and an automatic annotated
    /// failure screenshot whenever an assertion or interaction fails.
    pub fn run_case<F>(&mut self, category: &str, name: &str, body: F)
    where
        F: FnOnce(&mut CaseCtx<'_>) -> Result<()>,
    {
        if !self.should_run(category, name) {
            return;
        }
        let started = Instant::now();
        self.session.clear_annotations();
        let mut ctx = CaseCtx {
            session: self.session,
            config: self.config,
            steps: Vec::new(),
            artifacts: Vec::new(),
            findings: Vec::new(),
            distinct_colors: None,
            video_frames_added: 0,
        };

        let result = body(&mut ctx);
        let duration_ms = started.elapsed().as_millis() as u64;
        let frames_added = ctx.video_frames_added;
        let findings_count = ctx.findings.len();
        let mut artifacts = ctx.artifacts;
        let steps = ctx.steps;
        let findings = ctx.findings;
        let distinct_colors = ctx.distinct_colors;
        self.video_frames_captured += frames_added;
        self.total_visual_findings += findings_count;

        let (status, error) = match result {
            Ok(()) => {
                println!(
                    "  [PASS] {category}::{name} ({duration_ms} ms{})",
                    distinct_colors
                        .map(|c| format!(", colors={c}"))
                        .unwrap_or_default()
                );
                (CaseStatus::Passed, None)
            }
            Err(err) => {
                let msg = err.to_string();
                eprintln!("  [FAIL] {category}::{name} ({duration_ms} ms): {msg}");
                // Capture diagnostic annotated screenshot on failure.
                let safe = sanitize_filename(&format!("fail_{category}_{name}"));
                let rel = format!("screenshots/{safe}.png");
                let abs = self.config.out_dir.join(&rel);
                self.session
                    .annotate_banner(format!("FAILED: {category}::{name}"), true);
                if self.session.save_screenshot(&abs).is_ok() {
                    artifacts.push(ArtifactRef {
                        kind: "screenshot".to_owned(),
                        label: "Failure diagnostic".to_owned(),
                        path: rel,
                    });
                }
                self.session.clear_annotations();
                (CaseStatus::Failed, Some(msg))
            }
        };

        self.report.push(CaseReport {
            name: name.to_owned(),
            category: category.to_owned(),
            status,
            duration_ms,
            error,
            distinct_colors,
            steps,
            artifacts,
            findings,
        });
    }

    pub fn record_skipped(&mut self, category: &str, name: &str, reason: impl Into<String>) {
        if !self.should_run(category, name) {
            return;
        }
        let reason = reason.into();
        println!("  [SKIP] {category}::{name}: {reason}");
        self.report.push(CaseReport {
            name: name.to_owned(),
            category: category.to_owned(),
            status: CaseStatus::Skipped,
            duration_ms: 0,
            error: Some(reason),
            distinct_colors: None,
            steps: Vec::new(),
            artifacts: Vec::new(),
            findings: Vec::new(),
        });
    }

    pub fn list_catalog_pages(&mut self) -> Result<Vec<CatalogPageEntry>> {
        let value = self.session.invoke_action("catalog.list_pages", Value::Null)?;
        let arr = value
            .as_array()
            .ok_or_else(|| AutomationError::protocol("catalog.list_pages did not return an array"))?;
        let mut out = Vec::with_capacity(arr.len());
        for entry in arr {
            out.push(CatalogPageEntry {
                section: entry["section"].as_str().unwrap_or("Unknown").to_owned(),
                header: entry["header"].as_str().unwrap_or("").to_owned(),
            });
        }
        self.total_pages_discovered = out.len();
        Ok(out)
    }
}

pub struct CaseCtx<'a> {
    pub session: &'a mut Session,
    pub config: &'a SuiteConfig,
    pub steps: Vec<StepRecord>,
    pub artifacts: Vec<ArtifactRef>,
    pub findings: Vec<VisualFindingDto>,
    pub distinct_colors: Option<usize>,
    pub video_frames_added: usize,
}

impl<'a> CaseCtx<'a> {
    pub fn step<T, F>(&mut self, name: &str, f: F) -> Result<T>
    where
        F: FnOnce(&mut Session) -> Result<T>,
    {
        let started = Instant::now();
        let res = f(self.session);
        let duration_ms = started.elapsed().as_millis() as u64;
        match &res {
            Ok(_) => self.steps.push(StepRecord {
                name: name.to_owned(),
                duration_ms,
                ok: true,
                detail: None,
            }),
            Err(e) => self.steps.push(StepRecord {
                name: name.to_owned(),
                duration_ms,
                ok: false,
                detail: Some(e.to_string()),
            }),
        }
        res
    }

    pub fn navigate(&mut self, header: &str) -> Result<()> {
        let cfg = self.config;
        self.step(&format!("Navigate to '{header}'"), |s| {
            navigate_session(s, cfg, header)
        })
    }

    pub fn settle(&mut self) -> Result<()> {
        settle_session(self.session, self.config)
    }

    /// Captures a screenshot, verifies it is non-blank (`distinct_colors >= min_colors`),
    /// optionally writes it under `screenshots/<filename>.png`, and returns the `ImageBuffer`.
    pub fn capture_and_verify(
        &mut self,
        filename: Option<&str>,
        label: &str,
        min_colors: usize,
    ) -> Result<ImageBuffer> {
        let img = self.session.screenshot_annotated()?;
        let colors = img.sampled_distinct_colors();
        self.distinct_colors = Some(colors);
        if img.width < 32 || img.height < 32 {
            return Err(AutomationError::assertion(format!(
                "screenshot '{}' has degenerate dimensions {}x{}",
                label, img.width, img.height
            )));
        }
        if colors < min_colors {
            return Err(AutomationError::assertion(format!(
                "screenshot '{}' appears blank ({colors} distinct colors < {min_colors})",
                label
            )));
        }
        if let Some(stem) = filename {
            let safe = sanitize_filename(stem);
            let rel = format!("screenshots/{safe}.png");
            let abs = self.config.out_dir.join(&rel);
            img.save_png(&abs)?;
            self.artifacts.push(ArtifactRef {
                kind: "screenshot".to_owned(),
                label: label.to_owned(),
                path: rel,
            });
        }
        Ok(img)
    }

    /// Appends a frame to the run-wide annotated highlight video if `--video` is enabled.
    pub fn record_video_frame(&mut self, label: impl Into<String>, delay_ms: u16) {
        if !self.config.record_video {
            return;
        }
        let label_str = label.into();
        self.session.annotate_banner(
            format!("[{}] {}", self.config.platform_label, label_str),
            true,
        );
        if self
            .session
            .capture_video_frame(label_str, delay_ms)
            .is_ok()
        {
            self.video_frames_added += 1;
        }
        self.session.clear_annotations();
    }

    /// Runs `visual_audit()` and attaches any findings to the case report.
    pub fn record_visual_audit(&mut self) -> Result<VisualAuditReport> {
        let audit = self.session.visual_audit()?;
        self.findings.extend(audit.findings.iter().cloned());
        Ok(audit)
    }
}

pub fn navigate_session(session: &mut Session, config: &SuiteConfig, header: &str) -> Result<()> {
    let before_scenes = if !config.settle_delay.is_zero() {
        session.frame_stats().ok().map(|s| s.scene_updates)
    } else {
        None
    };
    let _ = session.invoke_action("catalog.navigate", json!({ "header": header }))?;
    settle_session(session, config)?;
    if let Some(prev) = before_scenes {
        let deadline = Instant::now() + std::time::Duration::from_millis(400);
        while Instant::now() < deadline {
            if let Ok(stats) = session.frame_stats() {
                if stats.scene_updates > prev {
                    break;
                }
            }
            let _ = session.pump_frame();
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
    }
    Ok(())
}

pub fn settle_session(session: &mut Session, config: &SuiteConfig) -> Result<()> {
    let _ = session.pump_frame();
    if !config.settle_delay.is_zero() {
        std::thread::sleep(config.settle_delay);
    }
    let _ = session.pump_frame();
    Ok(())
}

pub fn sanitize_filename(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || ch == '-' || ch == '_' {
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    out.trim_matches('_').to_owned()
}

pub fn ensure_output_dirs(out_dir: &Path) -> Result<()> {
    std::fs::create_dir_all(out_dir.join("screenshots"))?;
    std::fs::create_dir_all(out_dir.join("videos"))?;
    std::fs::create_dir_all(out_dir.join("scripts"))?;
    Ok(())
}
