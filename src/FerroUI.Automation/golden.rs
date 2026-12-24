//! Industry state-of-the-art Golden Visual Regression Testing engine & review tooling.
//!
//! Features (pure Rust, zero external crates):
//! - **YIQ Perceptual Color Distance** (Kotsarenko & Ramos 2010 — same perceptual model as
//!   `pixelmatch` / Playwright / Percy) with configurable color threshold (`0.0..=1.0`).
//! - **Anti-Aliasing Edge Detection** (Vysniauskas 2009) to distinguish subpixel font/curve
//!   anti-aliasing from true visual regressions (`ignore_antialiasing`).
//! - **SSIM (Structural Similarity Index)** over 8x8 luminance windows alongside pixel mismatch ratio.
//! - **Region & Selector Masking** for dynamic content (clocks, cursors, animated indicators).
//! - **Platform / Theme / DPI Baseline Hierarchy** with SHA-256 integrity `manifest.json`.
//! - **Rich Diff Artifacts**: `expected.png`, `actual.png`, `diff.png` (red mismatches, amber AA,
//!   cyan masked regions), and 3-panel `side_by_side.png` (`EXPECTED | ACTUAL | DIFF`).
//! - **Interactive 4-Mode HTML Review Workbench** (`Side-by-Side`, `Wipe Slider`, `Onion-Skin`,
//!   and `Blink/Flicker` compare) + **GitHub Actions Step Summary** Markdown generator.
//! - **Lifecycle Tooling**: `GoldenMode` (`Verify`, `UpdateMissing`, `UpdateAll`, `RecordOnly`),
//!   `FERROUI_UPDATE_GOLDENS` env override, `approve_from_results`, `prune_orphaned_baselines`,
//!   and `verify_manifest`.

use crate::annotation::{ImageBuffer, Rgba};
use crate::error::{AutomationError, Result};
use crate::protocol::RectF;
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};

/// Controls how [`GoldenSuite`] reacts to missing or mismatched golden baselines.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GoldenMode {
    /// Strict CI mode: fail on missing baselines or visual diffs exceeding thresholds.
    #[default]
    Verify,
    /// Create missing baselines automatically; strictly verify existing baselines.
    UpdateMissing,
    /// Overwrite all baselines with freshly captured actual images and update `manifest.json`.
    UpdateAll,
    /// Never fail assertions; write all actuals/diffs/reports for offline triage.
    RecordOnly,
}

impl GoldenMode {
    /// Reads `FERROUI_UPDATE_GOLDENS` (`1`/`all`/`true` -> `UpdateAll`, `missing` -> `UpdateMissing`,
    /// `record` -> `RecordOnly`, otherwise `Verify`).
    pub fn from_env() -> Self {
        match std::env::var("FERROUI_UPDATE_GOLDENS")
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase()
            .as_str()
        {
            "1" | "all" | "true" | "yes" => Self::UpdateAll,
            "missing" | "new" => Self::UpdateMissing,
            "record" | "triage" => Self::RecordOnly,
            _ => Self::Verify,
        }
    }
}

/// Rectangular region excluded from golden pixel comparison (e.g. live clock, animated cursor).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MaskRegion {
    pub rect: RectF,
    #[serde(default)]
    pub label: Option<String>,
}

impl MaskRegion {
    pub fn new(rect: RectF, label: impl Into<String>) -> Self {
        Self {
            rect,
            label: Some(label.into()),
        }
    }
}

/// Per-golden comparison thresholds and options.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GoldenOptions {
    /// Perceptual YIQ sensitivity threshold (`0.0` = exact RGB match, `0.1` = standard human
    /// perceptual tolerance, `1.0` = maximally permissive). Defaults to `0.10`.
    pub color_threshold: f64,
    /// Maximum fraction of unmasked pixels allowed to differ (`0.0..=1.0`). Defaults to `0.002` (0.2%).
    pub max_mismatch_ratio: f64,
    /// Optional absolute cap on differing pixels (applied in addition to `max_mismatch_ratio`).
    pub max_diff_pixels: Option<u64>,
    /// Minimum Structural Similarity Index (`0.0..=1.0`) required to pass. Defaults to `0.985`.
    pub min_ssim: f64,
    /// When true, subpixel anti-aliased edge pixels detected via Vysniauskas (2009) are excluded
    /// from the failure count (and highlighted in amber on the diff image). Defaults to `true`.
    pub ignore_antialiasing: bool,
    /// Explicit pixel rectangles to mask out during comparison.
    pub masks: Vec<MaskRegion>,
    /// Optional theme subdirectory (`"light"`, `"dark"`, `"high-contrast"`).
    pub theme: Option<String>,
}

impl Default for GoldenOptions {
    fn default() -> Self {
        Self {
            color_threshold: 0.10,
            max_mismatch_ratio: 0.002,
            max_diff_pixels: None,
            min_ssim: 0.985,
            ignore_antialiasing: true,
            masks: Vec::new(),
            theme: None,
        }
    }
}

impl GoldenOptions {
    /// Strict pixel-exact comparison (zero tolerance, no AA exclusion).
    pub fn strict() -> Self {
        Self {
            color_threshold: 0.0,
            max_mismatch_ratio: 0.0,
            max_diff_pixels: Some(0),
            min_ssim: 1.0,
            ignore_antialiasing: false,
            masks: Vec::new(),
            theme: None,
        }
    }

    pub fn color_threshold(mut self, v: f64) -> Self {
        self.color_threshold = v.clamp(0.0, 1.0);
        self
    }

    pub fn max_mismatch_ratio(mut self, ratio: f64) -> Self {
        self.max_mismatch_ratio = ratio.clamp(0.0, 1.0);
        self
    }

    pub fn min_ssim(mut self, ssim: f64) -> Self {
        self.min_ssim = ssim.clamp(0.0, 1.0);
        self
    }

    pub fn ignore_antialiasing(mut self, ignore: bool) -> Self {
        self.ignore_antialiasing = ignore;
        self
    }

    pub fn mask(mut self, rect: RectF, label: impl Into<String>) -> Self {
        self.masks.push(MaskRegion::new(rect, label));
        self
    }

    pub fn theme(mut self, theme: impl Into<String>) -> Self {
        self.theme = Some(theme.into());
        self
    }
}

/// Detailed perceptual & structural comparison output between two RGBA8 images.
#[derive(Clone, Debug)]
pub struct GoldenComparison {
    pub width: u32,
    pub height: u32,
    pub size_mismatch: bool,
    pub total_pixels: u64,
    pub compared_pixels: u64,
    pub masked_pixels: u64,
    pub diff_pixels: u64,
    pub aa_pixels_ignored: u64,
    pub mismatch_ratio: f64,
    pub ssim: f64,
    pub max_yiq_delta: f64,
    pub passed: bool,
    pub diff_image: ImageBuffer,
    pub side_by_side_image: ImageBuffer,
}

/// Outcome status of one golden test entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum GoldenStatus {
    Passed,
    Failed,
    Created,
    Updated,
    MissingBaseline,
}

/// Serializable record for one golden check, saved into `golden_results.json` and rendered by the
/// interactive HTML Review Workbench and CI Step Summary.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GoldenRecord {
    pub name: String,
    pub platform: String,
    #[serde(default)]
    pub theme: Option<String>,
    pub status: GoldenStatus,
    pub baseline_rel_path: String,
    pub expected_path: Option<String>,
    pub actual_path: Option<String>,
    pub diff_path: Option<String>,
    pub side_by_side_path: Option<String>,
    pub width: u32,
    pub height: u32,
    pub size_mismatch: bool,
    pub diff_pixels: u64,
    pub aa_pixels_ignored: u64,
    pub masked_pixels: u64,
    pub mismatch_ratio: f64,
    pub ssim: f64,
    pub threshold_ratio: f64,
    pub min_ssim: f64,
    pub actual_sha256: String,
    #[serde(default)]
    pub expected_sha256: Option<String>,
    #[serde(default)]
    pub message: Option<String>,
}

/// Integrity manifest stored alongside baselines (`<baselines_dir>/manifest.json`).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct GoldenManifest {
    pub schema_version: u32,
    pub entries: BTreeMap<String, ManifestEntry>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ManifestEntry {
    pub sha256: String,
    pub width: u32,
    pub height: u32,
    pub bytes: u64,
    #[serde(default)]
    pub platform: Option<String>,
    #[serde(default)]
    pub theme: Option<String>,
}

/// Collection of golden results from one test run.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct GoldenReport {
    pub platform: String,
    pub mode: GoldenMode,
    pub baselines_dir: String,
    pub records: Vec<GoldenRecord>,
}

impl GoldenReport {
    pub fn passed_count(&self) -> usize {
        self.records
            .iter()
            .filter(|r| matches!(r.status, GoldenStatus::Passed | GoldenStatus::Created | GoldenStatus::Updated))
            .count()
    }

    pub fn failed_count(&self) -> usize {
        self.records
            .iter()
            .filter(|r| matches!(r.status, GoldenStatus::Failed | GoldenStatus::MissingBaseline))
            .count()
    }

    pub fn write_json(&self, path: impl AsRef<Path>) -> Result<()> {
        if let Some(p) = path.as_ref().parent() {
            std::fs::create_dir_all(p)?;
        }
        std::fs::write(path, serde_json::to_string_pretty(self)?)?;
        Ok(())
    }

    /// Writes the standalone interactive 4-mode Golden Review Workbench HTML file.
    pub fn write_html(&self, path: impl AsRef<Path>) -> Result<()> {
        if let Some(p) = path.as_ref().parent() {
            std::fs::create_dir_all(p)?;
        }
        std::fs::write(path, render_golden_workbench_html(self))?;
        Ok(())
    }

    /// Writes standard JUnit XML (`golden_junit.xml`) so CI systems surface every Golden result.
    pub fn write_junit_xml(&self, path: impl AsRef<Path>) -> Result<()> {
        if let Some(p) = path.as_ref().parent() {
            std::fs::create_dir_all(p)?;
        }
        let mut xml = String::with_capacity(2048);
        xml.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
        xml.push_str(&format!(
            "<testsuite name=\"FerroUI.Golden.{}\" tests=\"{}\" failures=\"{}\" errors=\"0\" skipped=\"0\">\n",
            xml_escape_attr(&self.platform),
            self.records.len(),
            self.failed_count()
        ));
        for r in &self.records {
            let class = format!("golden.{}", r.theme.as_deref().unwrap_or("default"));
            xml.push_str(&format!(
                "  <testcase classname=\"{}\" name=\"{}\">",
                xml_escape_attr(&class),
                xml_escape_attr(&r.name)
            ));
            if matches!(r.status, GoldenStatus::Failed | GoldenStatus::MissingBaseline) {
                let msg = r
                    .message
                    .as_deref()
                    .unwrap_or("golden visual regression failure");
                xml.push_str(&format!(
                    "\n    <failure message=\"{}\">size={}x{} mismatch={:.4}% ({} px) ssim={:.4} baseline={}</failure>\n  ",
                    xml_escape_attr(msg),
                    r.width,
                    r.height,
                    r.mismatch_ratio * 100.0,
                    r.diff_pixels,
                    r.ssim,
                    xml_escape_attr(&r.baseline_rel_path)
                ));
            }
            xml.push_str("</testcase>\n");
        }
        xml.push_str("</testsuite>\n");
        std::fs::write(path, xml)?;
        Ok(())
    }

    /// Generates a GitHub Actions `$GITHUB_STEP_SUMMARY`-compatible Markdown summary table.
    pub fn to_github_markdown(&self) -> String {
        let mut md = String::new();
        md.push_str(&format!(
            "## FerroUI Golden Visual Regression Report (`{}`)\n\n",
            self.platform
        ));
        md.push_str(&format!(
            "- **Total**: {} | **Passed/Updated**: {} | **Failed**: {} | **Mode**: `{:?}`\n\n",
            self.records.len(),
            self.passed_count(),
            self.failed_count(),
            self.mode
        ));
        md.push_str("| Status | Golden | Theme | Size | Mismatch | AA Ignored | SSIM | Baseline |\n");
        md.push_str("|---|---|---|---|---:|---:|---:|---|\n");
        for r in &self.records {
            let badge = match r.status {
                GoldenStatus::Passed => "PASS",
                GoldenStatus::Created => "NEW",
                GoldenStatus::Updated => "UPDATED",
                GoldenStatus::MissingBaseline => "MISSING",
                GoldenStatus::Failed => "FAIL",
            };
            md.push_str(&format!(
                "| **{}** | `{}` | {} | {}x{} | {:.3}% ({} px) | {} | {:.4} | `{}` |\n",
                badge,
                r.name,
                r.theme.as_deref().unwrap_or("-"),
                r.width,
                r.height,
                r.mismatch_ratio * 100.0,
                r.diff_pixels,
                r.aa_pixels_ignored,
                r.ssim,
                r.baseline_rel_path
            ));
        }
        md
    }
}

/// Manages golden baselines, artifact generation, manifest updates, and interactive reports for a
/// test run.
pub struct GoldenSuite {
    baselines_dir: PathBuf,
    output_dir: PathBuf,
    platform: String,
    mode: GoldenMode,
    default_options: GoldenOptions,
    manifest: GoldenManifest,
    report: GoldenReport,
}

impl GoldenSuite {
    /// Creates a new golden suite comparing against `baselines_dir` and emitting diff/review
    /// artifacts into `output_dir`.
    pub fn new(
        baselines_dir: impl Into<PathBuf>,
        output_dir: impl Into<PathBuf>,
        platform: impl Into<String>,
        mode: GoldenMode,
    ) -> Self {
        let baselines_dir = baselines_dir.into();
        let output_dir = output_dir.into();
        let platform = platform.into();
        let manifest = load_manifest(&baselines_dir).unwrap_or_else(|_| GoldenManifest {
            schema_version: 1,
            entries: BTreeMap::new(),
        });
        let report = GoldenReport {
            platform: platform.clone(),
            mode,
            baselines_dir: baselines_dir.display().to_string(),
            records: Vec::new(),
        };
        Self {
            baselines_dir,
            output_dir,
            platform,
            mode,
            default_options: GoldenOptions::default(),
            manifest,
            report,
        }
    }

    pub fn with_default_options(mut self, options: GoldenOptions) -> Self {
        self.default_options = options;
        self
    }

    pub fn report(&self) -> &GoldenReport {
        &self.report
    }

    /// Resolves the baseline path for `name` using the hierarchy:
    /// `<platform>/<theme>/<name>.png` -> `<platform>/<name>.png` -> `<name>.png`.
    fn resolve_baseline(&self, name: &str, theme: Option<&str>) -> (PathBuf, String) {
        let safe_name = sanitize_golden_name(name);
        let safe_plat = sanitize_golden_name(&self.platform);
        let canonical_rel = match theme {
            Some(t) if !t.is_empty() => {
                format!("{safe_plat}/{}/{safe_name}.png", sanitize_golden_name(t))
            }
            _ => format!("{safe_plat}/{safe_name}.png"),
        };
        let canonical_abs = self.baselines_dir.join(&canonical_rel);
        if canonical_abs.exists() {
            return (canonical_abs, canonical_rel);
        }
        // Fallback 1: platform-wide without theme
        if theme.is_some() {
            let p_rel = format!("{safe_plat}/{safe_name}.png");
            let p_abs = self.baselines_dir.join(&p_rel);
            if p_abs.exists() {
                return (p_abs, p_rel);
            }
        }
        // Fallback 2: cross-platform shared baseline
        let root_rel = format!("{safe_name}.png");
        let root_abs = self.baselines_dir.join(&root_rel);
        if root_abs.exists() {
            return (root_abs, root_rel);
        }
        (canonical_abs, canonical_rel)
    }

    /// Evaluates one captured `actual` image against its golden baseline.
    ///
    /// Returns `Ok(GoldenRecord)` when verified/created/updated (or in `RecordOnly` mode), or
    /// `Err(AutomationError::Assertion)` when a regression or missing baseline fails in `Verify` mode.
    pub fn assert_image(
        &mut self,
        name: &str,
        actual: &ImageBuffer,
        options: Option<GoldenOptions>,
    ) -> Result<GoldenRecord> {
        let opts = options.unwrap_or_else(|| self.default_options.clone());
        let (baseline_abs, baseline_rel) = self.resolve_baseline(name, opts.theme.as_deref());
        let actual_png = actual.to_png()?;
        let actual_sha = sha256_hex(&actual_png);
        let safe_id = sanitize_golden_name(name);
        let art_dir = self.output_dir.join("golden_artifacts").join(&safe_id);
        std::fs::create_dir_all(&art_dir)?;

        let actual_rel = format!("golden_artifacts/{safe_id}/actual.png");
        std::fs::write(self.output_dir.join(&actual_rel), &actual_png)?;

        let exists = baseline_abs.exists();
        if !exists || self.mode == GoldenMode::UpdateAll {
            if self.mode == GoldenMode::UpdateAll || self.mode == GoldenMode::UpdateMissing {
                if let Some(parent) = baseline_abs.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                std::fs::write(&baseline_abs, &actual_png)?;
                self.manifest.schema_version = 1;
                self.manifest.entries.insert(
                    baseline_rel.clone(),
                    ManifestEntry {
                        sha256: actual_sha.clone(),
                        width: actual.width,
                        height: actual.height,
                        bytes: actual_png.len() as u64,
                        platform: Some(self.platform.clone()),
                        theme: opts.theme.clone(),
                    },
                );
                let status = if exists {
                    GoldenStatus::Updated
                } else {
                    GoldenStatus::Created
                };
                let rec = GoldenRecord {
                    name: name.to_owned(),
                    platform: self.platform.clone(),
                    theme: opts.theme,
                    status,
                    baseline_rel_path: baseline_rel,
                    expected_path: Some(actual_rel.clone()),
                    actual_path: Some(actual_rel),
                    diff_path: None,
                    side_by_side_path: None,
                    width: actual.width,
                    height: actual.height,
                    size_mismatch: false,
                    diff_pixels: 0,
                    aa_pixels_ignored: 0,
                    masked_pixels: 0,
                    mismatch_ratio: 0.0,
                    ssim: 1.0,
                    threshold_ratio: opts.max_mismatch_ratio,
                    min_ssim: opts.min_ssim,
                    actual_sha256: actual_sha.clone(),
                    expected_sha256: Some(actual_sha),
                    message: Some(if status == GoldenStatus::Created {
                        "Created new golden baseline".to_owned()
                    } else {
                        "Updated golden baseline".to_owned()
                    }),
                };
                self.report.records.push(rec.clone());
                return Ok(rec);
            }

            let msg = format!(
                "missing golden baseline '{}' (run with FERROUI_UPDATE_GOLDENS=missing to create)",
                baseline_abs.display()
            );
            let rec = GoldenRecord {
                name: name.to_owned(),
                platform: self.platform.clone(),
                theme: opts.theme,
                status: GoldenStatus::MissingBaseline,
                baseline_rel_path: baseline_rel,
                expected_path: None,
                actual_path: Some(actual_rel),
                diff_path: None,
                side_by_side_path: None,
                width: actual.width,
                height: actual.height,
                size_mismatch: false,
                diff_pixels: 0,
                aa_pixels_ignored: 0,
                masked_pixels: 0,
                mismatch_ratio: 1.0,
                ssim: 0.0,
                threshold_ratio: opts.max_mismatch_ratio,
                min_ssim: opts.min_ssim,
                actual_sha256: actual_sha,
                expected_sha256: None,
                message: Some(msg.clone()),
            };
            self.report.records.push(rec.clone());
            if self.mode == GoldenMode::RecordOnly {
                return Ok(rec);
            }
            return Err(AutomationError::assertion(msg));
        }

        let expected_bytes = std::fs::read(&baseline_abs)?;
        let expected_sha = sha256_hex(&expected_bytes);
        let expected_img = ImageBuffer::from_png(&expected_bytes)?;

        let expected_rel = format!("golden_artifacts/{safe_id}/expected.png");
        std::fs::write(self.output_dir.join(&expected_rel), &expected_bytes)?;

        let cmp = compare_images(&expected_img, actual, &opts);

        let (diff_rel, sbs_rel) = if !cmp.passed || cmp.diff_pixels > 0 {
            let d_rel = format!("golden_artifacts/{safe_id}/diff.png");
            let s_rel = format!("golden_artifacts/{safe_id}/side_by_side.png");
            cmp.diff_image.save_png(self.output_dir.join(&d_rel))?;
            cmp.side_by_side_image
                .save_png(self.output_dir.join(&s_rel))?;
            (Some(d_rel), Some(s_rel))
        } else {
            (None, None)
        };

        let status = if cmp.passed {
            GoldenStatus::Passed
        } else {
            GoldenStatus::Failed
        };
        let message = if cmp.passed {
            None
        } else {
            Some(format!(
                "golden '{}' regression: mismatch={:.3}% ({} px > limit {:.3}%), SSIM={:.4} (min {:.4}){}",
                name,
                cmp.mismatch_ratio * 100.0,
                cmp.diff_pixels,
                opts.max_mismatch_ratio * 100.0,
                cmp.ssim,
                opts.min_ssim,
                if cmp.size_mismatch {
                    format!(
                        ", size mismatch expected={}x{} actual={}x{}",
                        expected_img.width, expected_img.height, actual.width, actual.height
                    )
                } else {
                    String::new()
                }
            ))
        };

        let rec = GoldenRecord {
            name: name.to_owned(),
            platform: self.platform.clone(),
            theme: opts.theme,
            status,
            baseline_rel_path: baseline_rel,
            expected_path: Some(expected_rel),
            actual_path: Some(actual_rel),
            diff_path: diff_rel,
            side_by_side_path: sbs_rel,
            width: cmp.width,
            height: cmp.height,
            size_mismatch: cmp.size_mismatch,
            diff_pixels: cmp.diff_pixels,
            aa_pixels_ignored: cmp.aa_pixels_ignored,
            masked_pixels: cmp.masked_pixels,
            mismatch_ratio: cmp.mismatch_ratio,
            ssim: cmp.ssim,
            threshold_ratio: opts.max_mismatch_ratio,
            min_ssim: opts.min_ssim,
            actual_sha256: actual_sha,
            expected_sha256: Some(expected_sha),
            message: message.clone(),
        };
        self.report.records.push(rec.clone());

        if !cmp.passed && self.mode != GoldenMode::RecordOnly {
            return Err(AutomationError::assertion(
                message.unwrap_or_else(|| format!("golden '{name}' failed")),
            ));
        }
        Ok(rec)
    }

    /// Writes `golden_results.json`, `golden_report.html` (interactive 4-mode review workbench),
    /// `golden_summary.md` (CI step summary), `golden_junit.xml` (CI JUnit ingestion), and updates
    /// `manifest.json` when baselines changed.
    pub fn finish(&self) -> Result<&GoldenReport> {
        std::fs::create_dir_all(&self.output_dir)?;
        self.report
            .write_json(self.output_dir.join("golden_results.json"))?;
        self.report
            .write_html(self.output_dir.join("golden_report.html"))?;
        self.report
            .write_junit_xml(self.output_dir.join("golden_junit.xml"))?;
        std::fs::write(
            self.output_dir.join("golden_summary.md"),
            self.report.to_github_markdown(),
        )?;
        if matches!(self.mode, GoldenMode::UpdateAll | GoldenMode::UpdateMissing)
            && !self.manifest.entries.is_empty()
        {
            save_manifest(&self.baselines_dir, &self.manifest)?;
        }
        Ok(&self.report)
    }
}

// =============================================================================
// Core Perceptual YIQ + Anti-Aliasing + SSIM Comparison Engine
// =============================================================================

/// Compares `expected` and `actual` using perceptual YIQ distance, Vysniauskas (2009)
/// anti-aliasing edge detection, 8x8 block SSIM, and mask regions, emitting both a highlighted
/// diff map and a 3-panel `EXPECTED | ACTUAL | DIFF` comparison strip.
pub fn compare_images(
    expected: &ImageBuffer,
    actual: &ImageBuffer,
    opts: &GoldenOptions,
) -> GoldenComparison {
    let w = expected.width.max(actual.width).max(1);
    let h = expected.height.max(actual.height).max(1);
    let size_mismatch = expected.width != actual.width || expected.height != actual.height;
    let total_pixels = u64::from(w) * u64::from(h);

    let exp_padded = pad_image(expected, w, h);
    let act_padded = pad_image(actual, w, h);

    // Kotsarenko & Ramos (2010) maximum YIQ squared perceptual distance for [0..1] threshold.
    let max_delta = 35_215.0 * opts.color_threshold * opts.color_threshold;
    let mut diff_pixels = 0u64;
    let mut aa_pixels_ignored = 0u64;
    let mut masked_pixels = 0u64;
    let mut max_yiq_delta = 0.0_f64;

    let mut diff_buf = ImageBuffer::solid(w, h, Rgba::new(0, 0, 0, 255));

    for y in 0..h {
        for x in 0..w {
            let idx = ((y as usize) * (w as usize) + (x as usize)) * 4;
            let in_mask = opts.masks.iter().any(|m| {
                let fx = f64::from(x);
                let fy = f64::from(y);
                fx >= m.rect.x
                    && fx < m.rect.right()
                    && fy >= m.rect.y
                    && fy < m.rect.bottom()
            });
            if in_mask {
                masked_pixels += 1;
                // Render cyan diagonal hatch over dimmed baseline for visual clarity.
                let stripe = ((x + y) / 4) % 2 == 0;
                let col = if stripe {
                    Rgba::new(0, 195, 220, 255)
                } else {
                    Rgba::new(20, 70, 90, 255)
                };
                diff_buf.pixels[idx..idx + 4].copy_from_slice(&[col.r, col.g, col.b, 255]);
                continue;
            }

            let out_of_bounds = x >= expected.width
                || y >= expected.height
                || x >= actual.width
                || y >= actual.height;

            let delta = if out_of_bounds {
                35_215.0
            } else {
                yiq_color_delta(
                    &exp_padded.pixels[idx..idx + 4],
                    &act_padded.pixels[idx..idx + 4],
                )
            };
            if delta > max_yiq_delta {
                max_yiq_delta = delta;
            }

            if delta > max_delta {
                let is_aa = !out_of_bounds
                    && opts.ignore_antialiasing
                    && (is_antialiased(&exp_padded, x, y, Some(&act_padded))
                        || is_antialiased(&act_padded, x, y, Some(&exp_padded)));
                if is_aa {
                    aa_pixels_ignored += 1;
                    // Amber highlight for ignored anti-aliased edge pixels.
                    diff_buf.pixels[idx..idx + 4].copy_from_slice(&[245, 180, 40, 255]);
                } else {
                    diff_pixels += 1;
                    // Vivid red highlight for genuine regressions.
                    diff_buf.pixels[idx..idx + 4].copy_from_slice(&[235, 38, 65, 255]);
                }
            } else {
                // Soft dimmed grayscale context from expected image.
                let lum = ((u16::from(exp_padded.pixels[idx]) * 3
                    + u16::from(exp_padded.pixels[idx + 1]) * 6
                    + u16::from(exp_padded.pixels[idx + 2]))
                    / 10) as u8;
                let dimmed = (u16::from(lum) / 3 + 170).min(255) as u8;
                diff_buf.pixels[idx..idx + 4].copy_from_slice(&[dimmed, dimmed, dimmed, 255]);
            }
        }
    }

    // Draw mask border + optional mask label on the diff buffer for visual clarity.
    for m in &opts.masks {
        diff_buf.stroke_rect(m.rect, Rgba::CYAN, 2);
        if let Some(ref lbl) = m.label {
            diff_buf.draw_text(
                m.rect.x.round() as i32 + 4,
                m.rect.y.round() as i32 + 4,
                &format!("MASK: {lbl}"),
                Rgba::WHITE,
                1,
            );
        }
    }

    let compared_pixels = total_pixels.saturating_sub(masked_pixels).max(1);
    let mismatch_ratio = diff_pixels as f64 / compared_pixels as f64;
    let ssim = compute_ssim(&exp_padded, &act_padded, &opts.masks);

    let within_ratio = mismatch_ratio <= opts.max_mismatch_ratio;
    let within_abs = opts.max_diff_pixels.is_none_or(|cap| diff_pixels <= cap);
    let within_ssim = ssim >= opts.min_ssim;
    let passed = !size_mismatch && within_ratio && within_abs && within_ssim;

    let side_by_side_image = build_side_by_side(&exp_padded, &act_padded, &diff_buf);

    GoldenComparison {
        width: w,
        height: h,
        size_mismatch,
        total_pixels,
        compared_pixels,
        masked_pixels,
        diff_pixels,
        aa_pixels_ignored,
        mismatch_ratio,
        ssim,
        max_yiq_delta,
        passed,
        diff_image: diff_buf,
        side_by_side_image,
    }
}

fn pad_image(src: &ImageBuffer, w: u32, h: u32) -> ImageBuffer {
    if src.width == w && src.height == h {
        return src.clone();
    }
    let mut out = ImageBuffer::solid(w, h, Rgba::new(24, 24, 28, 255));
    let copy_w = src.width.min(w) as usize;
    let copy_h = src.height.min(h) as usize;
    for y in 0..copy_h {
        let s_off = y * (src.width as usize) * 4;
        let d_off = y * (w as usize) * 4;
        out.pixels[d_off..d_off + copy_w * 4]
            .copy_from_slice(&src.pixels[s_off..s_off + copy_w * 4]);
    }
    out
}

/// Kotsarenko & Ramos (2010) perceptual YIQ squared color difference (alpha-blended over white).
fn yiq_color_delta(a: &[u8], b: &[u8]) -> f64 {
    if a == b {
        return 0.0;
    }
    let (r1, g1, b1) = blend_white(a);
    let (r2, g2, b2) = blend_white(b);
    let dr = r1 - r2;
    let dg = g1 - g2;
    let db = b1 - b2;
    let dy = dr * 0.29889531 + dg * 0.58662247 + db * 0.11448223;
    let di = dr * 0.59597799 - dg * 0.27417610 - db * 0.32180189;
    let dq = dr * 0.21147017 - dg * 0.52261711 + db * 0.31114694;
    0.5053 * dy * dy + 0.299 * di * di + 0.1957 * dq * dq
}

#[inline]
fn blend_white(px: &[u8]) -> (f64, f64, f64) {
    let a = f64::from(px[3]) / 255.0;
    if (a - 1.0).abs() < 1e-6 {
        (f64::from(px[0]), f64::from(px[1]), f64::from(px[2]))
    } else {
        let inv = (1.0 - a) * 255.0;
        (
            f64::from(px[0]) * a + inv,
            f64::from(px[1]) * a + inv,
            f64::from(px[2]) * a + inv,
        )
    }
}

#[inline]
fn y_luma(img: &ImageBuffer, x: u32, y: u32) -> f64 {
    let idx = ((y as usize) * (img.width as usize) + (x as usize)) * 4;
    let (r, g, b) = blend_white(&img.pixels[idx..idx + 4]);
    r * 0.29889531 + g * 0.58662247 + b * 0.11448223
}

/// Vysniauskas (2009) anti-aliasing edge detector: checks whether `(x, y)` lies on a high-contrast
/// 1px edge flanked by uniform regions on both sides.
fn is_antialiased(img: &ImageBuffer, x: u32, y: u32, other: Option<&ImageBuffer>) -> bool {
    let x0 = x.saturating_sub(1);
    let y0 = y.saturating_sub(1);
    let x2 = (x + 1).min(img.width - 1);
    let y2 = (y + 1).min(img.height - 1);

    let center_y = y_luma(img, x, y);
    let mut zeroes = if x == x0 || x == x2 || y == y0 || y == y2 {
        1
    } else {
        0
    };
    let mut min_delta = 0.0_f64;
    let mut max_delta = 0.0_f64;
    let mut min_pt = (x, y);
    let mut max_pt = (x, y);

    for ny in y0..=y2 {
        for nx in x0..=x2 {
            if nx == x && ny == y {
                continue;
            }
            let d = y_luma(img, nx, ny) - center_y;
            if d.abs() < 0.01 {
                zeroes += 1;
                if zeroes > 2 {
                    return false;
                }
            } else if d < min_delta {
                min_delta = d;
                min_pt = (nx, ny);
            } else if d > max_delta {
                max_delta = d;
                max_pt = (nx, ny);
            }
        }
    }

    if min_delta == 0.0 || max_delta == 0.0 {
        return false;
    }

    let check_siblings = |pt: (u32, u32)| -> bool {
        has_many_siblings(img, pt.0, pt.1)
            && other.is_none_or(|o| has_many_siblings(o, pt.0, pt.1))
    };

    check_siblings(min_pt) || check_siblings(max_pt)
}

fn has_many_siblings(img: &ImageBuffer, x: u32, y: u32) -> bool {
    let x0 = x.saturating_sub(1);
    let y0 = y.saturating_sub(1);
    let x2 = (x + 1).min(img.width - 1);
    let y2 = (y + 1).min(img.height - 1);
    let c_idx = ((y as usize) * (img.width as usize) + (x as usize)) * 4;
    let c = &img.pixels[c_idx..c_idx + 4];
    let mut zeroes = if x == x0 || x == x2 || y == y0 || y == y2 {
        1
    } else {
        0
    };
    for ny in y0..=y2 {
        for nx in x0..=x2 {
            if nx == x && ny == y {
                continue;
            }
            let idx = ((ny as usize) * (img.width as usize) + (nx as usize)) * 4;
            if &img.pixels[idx..idx + 4] == c {
                zeroes += 1;
                if zeroes > 2 {
                    return true;
                }
            }
        }
    }
    false
}

/// Computes mean Structural Similarity Index (SSIM) over 8x8 luminance windows, skipping masked areas.
fn compute_ssim(a: &ImageBuffer, b: &ImageBuffer, masks: &[MaskRegion]) -> f64 {
    const C1: f64 = (0.01 * 255.0) * (0.01 * 255.0);
    const C2: f64 = (0.03 * 255.0) * (0.03 * 255.0);
    let step = 8u32;
    let mut ssim_sum = 0.0_f64;
    let mut blocks = 0u64;

    let mut by = 0u32;
    while by < a.height {
        let bh = step.min(a.height - by);
        let mut bx = 0u32;
        while bx < a.width {
            let bw = step.min(a.width - bx);
            let mut sum_a = 0.0;
            let mut sum_b = 0.0;
            let mut sum_aa = 0.0;
            let mut sum_bb = 0.0;
            let mut sum_ab = 0.0;
            let mut n = 0u32;

            for y in by..by + bh {
                for x in bx..bx + bw {
                    let masked = masks.iter().any(|m| {
                        let fx = f64::from(x);
                        let fy = f64::from(y);
                        fx >= m.rect.x
                            && fx < m.rect.right()
                            && fy >= m.rect.y
                            && fy < m.rect.bottom()
                    });
                    if masked {
                        continue;
                    }
                    let la = y_luma(a, x, y);
                    let lb = y_luma(b, x, y);
                    sum_a += la;
                    sum_b += lb;
                    sum_aa += la * la;
                    sum_bb += lb * lb;
                    sum_ab += la * lb;
                    n += 1;
                }
            }

            if n > 0 {
                let nf = f64::from(n);
                let mu_a = sum_a / nf;
                let mu_b = sum_b / nf;
                let var_a = (sum_aa / nf - mu_a * mu_a).max(0.0);
                let var_b = (sum_bb / nf - mu_b * mu_b).max(0.0);
                let cov = sum_ab / nf - mu_a * mu_b;
                let num = (2.0 * mu_a * mu_b + C1) * (2.0 * cov + C2);
                let den = (mu_a * mu_a + mu_b * mu_b + C1) * (var_a + var_b + C2);
                ssim_sum += (num / den).clamp(0.0, 1.0);
                blocks += 1;
            }
            bx += step;
        }
        by += step;
    }

    if blocks == 0 {
        1.0
    } else {
        ssim_sum / (blocks as f64)
    }
}

fn build_side_by_side(
    expected: &ImageBuffer,
    actual: &ImageBuffer,
    diff: &ImageBuffer,
) -> ImageBuffer {
    let w = expected.width;
    let h = expected.height;
    let gap = 8u32;
    let header_h = 26u32;
    let total_w = w * 3 + gap * 2;
    let total_h = h + header_h;
    let mut out = ImageBuffer::solid(total_w, total_h, Rgba::new(24, 28, 36, 255));

    // Draw header bars and panel labels.
    let panels = [
        (0u32, expected, "EXPECTED", Rgba::new(34, 139, 94, 255)),
        (w + gap, actual, "ACTUAL", Rgba::new(37, 99, 235, 255)),
        ((w + gap) * 2, diff, "DIFF (RED=FAIL, AMBER=AA)", Rgba::new(210, 42, 64, 255)),
    ];
    for (ox, img, title, accent) in panels {
        out.fill_rect(
            RectF::new(f64::from(ox), 0.0, f64::from(w), f64::from(header_h)),
            accent,
        );
        out.draw_text(ox as i32 + 8, 6, title, Rgba::WHITE, 2);
        for y in 0..h {
            let s_off = (y as usize) * (w as usize) * 4;
            let d_off = (((y + header_h) as usize) * (total_w as usize) + (ox as usize)) * 4;
            out.pixels[d_off..d_off + (w as usize) * 4]
                .copy_from_slice(&img.pixels[s_off..s_off + (w as usize) * 4]);
        }
    }
    out
}

// =============================================================================
// Manifest, Approval & Pruning Tooling
// =============================================================================

pub fn load_manifest(baselines_dir: &Path) -> Result<GoldenManifest> {
    let p = baselines_dir.join("manifest.json");
    if !p.exists() {
        return Ok(GoldenManifest {
            schema_version: 1,
            entries: BTreeMap::new(),
        });
    }
    let text = std::fs::read_to_string(p)?;
    Ok(serde_json::from_str(&text)?)
}

pub fn save_manifest(baselines_dir: &Path, manifest: &GoldenManifest) -> Result<()> {
    std::fs::create_dir_all(baselines_dir)?;
    std::fs::write(
        baselines_dir.join("manifest.json"),
        serde_json::to_string_pretty(manifest)?,
    )?;
    Ok(())
}

/// Verifies every entry in `<baselines_dir>/manifest.json` exists and matches its SHA-256 checksum.
pub fn verify_manifest(baselines_dir: &Path) -> Result<Vec<String>> {
    let manifest = load_manifest(baselines_dir)?;
    let mut issues = Vec::new();
    for (rel, entry) in &manifest.entries {
        let abs = baselines_dir.join(rel);
        if !abs.exists() {
            issues.push(format!("missing baseline file: {rel}"));
            continue;
        }
        let bytes = std::fs::read(&abs)?;
        let sha = sha256_hex(&bytes);
        if sha != entry.sha256 {
            issues.push(format!(
                "SHA-256 mismatch for {rel}: expected {}, got {sha}",
                entry.sha256
            ));
        }
    }
    Ok(issues)
}

/// Approves actual screenshots from a `golden_results.json` report into `baselines_dir`, updating
/// `manifest.json` cleanly. Optional `filter` restricts approval to matching golden names.
pub fn approve_from_results(
    results_json: &Path,
    baselines_dir: &Path,
    filter: Option<&str>,
) -> Result<usize> {
    let report: GoldenReport = serde_json::from_str(&std::fs::read_to_string(results_json)?)?;
    let report_dir = results_json.parent().unwrap_or_else(|| Path::new("."));
    let mut manifest = load_manifest(baselines_dir)?;
    manifest.schema_version = 1;
    let mut approved = 0usize;

    for rec in &report.records {
        if let Some(f) = filter {
            if !rec.name.contains(f) && !rec.baseline_rel_path.contains(f) {
                continue;
            }
        }
        let Some(ref actual_rel) = rec.actual_path else {
            continue;
        };
        let actual_abs = report_dir.join(actual_rel);
        if !actual_abs.exists() {
            continue;
        }
        let bytes = std::fs::read(&actual_abs)?;
        let img = ImageBuffer::from_png(&bytes)?;
        let dest = baselines_dir.join(&rec.baseline_rel_path);
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::write(&dest, &bytes)?;
        manifest.entries.insert(
            rec.baseline_rel_path.clone(),
            ManifestEntry {
                sha256: sha256_hex(&bytes),
                width: img.width,
                height: img.height,
                bytes: bytes.len() as u64,
                platform: Some(rec.platform.clone()),
                theme: rec.theme.clone(),
            },
        );
        approved += 1;
    }

    save_manifest(baselines_dir, &manifest)?;
    Ok(approved)
}

/// Finds (and optionally deletes when `dry_run == false`) baseline PNGs in `baselines_dir` that
/// are not referenced by any entry in `results_json`.
pub fn prune_orphaned_baselines(
    baselines_dir: &Path,
    results_json: &Path,
    dry_run: bool,
) -> Result<Vec<String>> {
    let report: GoldenReport = serde_json::from_str(&std::fs::read_to_string(results_json)?)?;
    let used: HashSet<String> = report
        .records
        .iter()
        .map(|r| r.baseline_rel_path.clone())
        .collect();
    let mut orphans = Vec::new();
    collect_pngs_recursive(baselines_dir, baselines_dir, &used, &mut orphans)?;
    if !dry_run {
        let mut manifest = load_manifest(baselines_dir)?;
        for rel in &orphans {
            let _ = std::fs::remove_file(baselines_dir.join(rel));
            manifest.entries.remove(rel);
        }
        save_manifest(baselines_dir, &manifest)?;
    }
    Ok(orphans)
}

fn collect_pngs_recursive(
    root: &Path,
    dir: &Path,
    used: &HashSet<String>,
    out: &mut Vec<String>,
) -> Result<()> {
    if !dir.exists() {
        return Ok(());
    }
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        if path.is_dir() {
            collect_pngs_recursive(root, &path, used, out)?;
        } else if path.extension().and_then(|e| e.to_str()) == Some("png") {
            if let Ok(rel) = path.strip_prefix(root) {
                let rel_str = rel.to_string_lossy().replace('\\', "/");
                if !used.contains(&rel_str) {
                    out.push(rel_str);
                }
            }
        }
    }
    Ok(())
}

// =============================================================================
// Interactive 4-Mode Golden Review Workbench HTML
// =============================================================================

fn render_golden_workbench_html(report: &GoldenReport) -> String {
    let data_json = serde_json::to_string(report).unwrap_or_else(|_| "{}".to_owned());
    format!(
        r#"<!DOCTYPE html>
<html lang="en">
<head>
<meta charset="utf-8"/>
<meta name="viewport" content="width=device-width, initial-scale=1"/>
<title>FerroUI Golden Visual Regression Workbench — {platform}</title>
<style>
  :root {{ --bg:#0d1117; --card:#161b22; --border:#30363d; --fg:#e6edf3; --muted:#8b949e; --pass:#2ea043; --fail:#f85149; --new:#58a6ff; --warn:#d29922; }}
  * {{ box-sizing:border-box; }}
  body {{ margin:0; font-family:-apple-system,BlinkMacSystemFont,"Segoe UI",Roboto,sans-serif; background:var(--bg); color:var(--fg); }}
  header {{ padding:20px 28px; border-bottom:1px solid var(--border); display:flex; flex-wrap:wrap; align-items:center; justify-content:space-between; gap:16px; }}
  h1 {{ margin:0; font-size:20px; }}
  .kpis {{ display:flex; gap:12px; flex-wrap:wrap; }}
  .kpi {{ background:var(--card); border:1px solid var(--border); border-radius:8px; padding:8px 14px; font-size:13px; }}
  .kpi b {{ font-size:16px; margin-left:6px; }}
  .toolbar {{ padding:14px 28px; display:flex; gap:10px; align-items:center; border-bottom:1px solid var(--border); flex-wrap:wrap; }}
  button.pill {{ background:var(--card); color:var(--fg); border:1px solid var(--border); border-radius:999px; padding:6px 14px; cursor:pointer; font-size:13px; }}
  button.pill.active {{ background:#1f6feb; border-color:#388bfd; }}
  main {{ padding:20px 28px; display:flex; flex-direction:column; gap:20px; }}
  .card {{ background:var(--card); border:1px solid var(--border); border-radius:10px; overflow:hidden; }}
  .card-head {{ padding:14px 18px; display:flex; justify-content:space-between; align-items:center; flex-wrap:wrap; gap:10px; border-bottom:1px solid var(--border); }}
  .badge {{ padding:3px 10px; border-radius:999px; font-size:12px; font-weight:600; text-transform:uppercase; }}
  .badge.passed {{ background:rgba(46,160,67,.2); color:#3fb950; }}
  .badge.failed, .badge.missing_baseline {{ background:rgba(248,81,73,.2); color:#ff7b72; }}
  .badge.created, .badge.updated {{ background:rgba(88,166,255,.2); color:#79c0ff; }}
  .meta {{ color:var(--muted); font-size:12px; display:flex; gap:14px; flex-wrap:wrap; }}
  .modes {{ display:flex; gap:6px; padding:10px 18px; background:#0d1117; border-bottom:1px solid var(--border); flex-wrap:wrap; align-items:center; }}
  .stage {{ padding:16px; background:#090c10; overflow:auto; }}
  .sbs {{ display:grid; grid-template-columns:repeat(auto-fit,minmax(260px,1fr)); gap:12px; }}
  .sbs figure {{ margin:0; background:#161b22; border:1px solid var(--border); border-radius:6px; overflow:hidden; }}
  .sbs figcaption {{ padding:6px 10px; font-size:12px; color:var(--muted); border-bottom:1px solid var(--border); }}
  .sbs img {{ width:100%; display:block; }}
  .wipe-wrap, .onion-wrap {{ position:relative; display:inline-block; max-width:100%; border:1px solid var(--border); }}
  .wipe-wrap img, .onion-wrap img {{ display:block; max-width:100%; height:auto; }}
  .wipe-top {{ position:absolute; top:0; left:0; height:100%; overflow:hidden; border-right:2px solid #58a6ff; }}
  .onion-top {{ position:absolute; top:0; left:0; width:100%; height:100%; }}
  .ctrl-row {{ margin-top:10px; display:flex; align-items:center; gap:12px; font-size:13px; color:var(--muted); }}
  code.cmd {{ display:block; margin-top:10px; padding:8px 12px; background:#0d1117; border:1px solid var(--border); border-radius:6px; font-size:12px; color:#79c0ff; overflow-x:auto; }}
</style>
</head>
<body>
<header>
  <div>
    <h1>FerroUI Golden Visual Regression Workbench</h1>
    <div class="meta">Platform: <b>{platform}</b> &middot; Mode: <b>{mode:?}</b></div>
  </div>
  <div class="kpis" id="kpis"></div>
</header>
<div class="toolbar">
  <button class="pill active" onclick="setFilter('all', this)">All</button>
  <button class="pill" onclick="setFilter('failed', this)">Failed / Missing</button>
  <button class="pill" onclick="setFilter('created', this)">New / Updated</button>
  <button class="pill" onclick="setFilter('passed', this)">Passed</button>
</div>
<main id="list"></main>
<script>
const REPORT = {data_json};
let FILTER = 'all';
const blinkTimers = new Map();

function setFilter(f, btn) {{
  FILTER = f;
  document.querySelectorAll('.toolbar .pill').forEach(b => b.classList.remove('active'));
  btn.classList.add('active');
  render();
}}

function renderKpis() {{
  const total = REPORT.records.length;
  const passed = REPORT.records.filter(r => r.status === 'passed').length;
  const failed = REPORT.records.filter(r => r.status === 'failed' || r.status === 'missing_baseline').length;
  const updated = REPORT.records.filter(r => r.status === 'created' || r.status === 'updated').length;
  const avgSsim = total ? (REPORT.records.reduce((a, r) => a + r.ssim, 0) / total) : 1;
  document.getElementById('kpis').innerHTML = `
    <div class="kpi">Total<b>${{total}}</b></div>
    <div class="kpi">Passed<b style="color:#3fb950">${{passed}}</b></div>
    <div class="kpi">New/Updated<b style="color:#79c0ff">${{updated}}</b></div>
    <div class="kpi">Failed<b style="color:#ff7b72">${{failed}}</b></div>
    <div class="kpi">Avg SSIM<b>${{avgSsim.toFixed(4)}}</b></div>`;
}}

function showMode(idx, mode, btn) {{
  if (blinkTimers.has(idx)) {{ clearInterval(blinkTimers.get(idx)); blinkTimers.delete(idx); }}
  const card = document.getElementById('card-' + idx);
  card.querySelectorAll('.modes .pill').forEach(b => b.classList.remove('active'));
  btn.classList.add('active');
  const r = REPORT.records[idx];
  const stage = document.getElementById('stage-' + idx);
  if (mode === 'sbs') {{
    stage.innerHTML = `<div class="sbs">
      ${{r.expected_path ? `<figure><figcaption>Expected Baseline</figcaption><img src="${{r.expected_path}}"/></figure>` : ''}}
      ${{r.actual_path ? `<figure><figcaption>Actual Capture</figcaption><img src="${{r.actual_path}}"/></figure>` : ''}}
      ${{r.diff_path ? `<figure><figcaption>Perceptual Diff (Red=Fail, Amber=AA, Cyan=Mask)</figcaption><img src="${{r.diff_path}}"/></figure>` : ''}}
    </div>`;
  }} else if (mode === 'wipe' && r.expected_path && r.actual_path) {{
    stage.innerHTML = `
      <div class="wipe-wrap">
        <img src="${{r.actual_path}}"/>
        <div class="wipe-top" id="wipe-${{idx}}" style="width:50%"><img src="${{r.expected_path}}"/></div>
      </div>
      <div class="ctrl-row">Expected &harr; Actual: <input type="range" min="0" max="100" value="50" oninput="document.getElementById('wipe-${{idx}}').style.width=this.value+'%'"/></div>`;
  }} else if (mode === 'onion' && r.expected_path && r.actual_path) {{
    stage.innerHTML = `
      <div class="onion-wrap">
        <img src="${{r.expected_path}}"/>
        <img class="onion-top" id="onion-${{idx}}" src="${{r.actual_path}}" style="opacity:0.5"/>
      </div>
      <div class="ctrl-row">Actual Opacity: <input type="range" min="0" max="100" value="50" oninput="document.getElementById('onion-${{idx}}').style.opacity=this.value/100"/></div>`;
  }} else if (mode === 'blink' && r.expected_path && r.actual_path) {{
    let showActual = false;
    stage.innerHTML = `<div class="meta" style="margin-bottom:8px">Showing: <b id="blink-lbl-${{idx}}">Expected</b></div><img id="blink-img-${{idx}}" src="${{r.expected_path}}" style="max-width:100%;border:1px solid var(--border)"/>`;
    const t = setInterval(() => {{
      showActual = !showActual;
      const im = document.getElementById('blink-img-' + idx);
      const lb = document.getElementById('blink-lbl-' + idx);
      if (!im) {{ clearInterval(t); return; }}
      im.src = showActual ? r.actual_path : r.expected_path;
      lb.textContent = showActual ? 'Actual' : 'Expected';
    }}, 450);
    blinkTimers.set(idx, t);
  }}
}}

function render() {{
  blinkTimers.forEach(t => clearInterval(t));
  blinkTimers.clear();
  const list = document.getElementById('list');
  list.innerHTML = '';
  REPORT.records.forEach((r, idx) => {{
    if (FILTER === 'failed' && r.status !== 'failed' && r.status !== 'missing_baseline') return;
    if (FILTER === 'created' && r.status !== 'created' && r.status !== 'updated') return;
    if (FILTER === 'passed' && r.status !== 'passed') return;
    const el = document.createElement('section');
    el.className = 'card';
    el.id = 'card-' + idx;
    const hasPair = r.expected_path && r.actual_path;
    el.innerHTML = `
      <div class="card-head">
        <div>
          <span class="badge ${{r.status}}">${{r.status}}</span>
          <strong style="margin-left:10px">${{r.name}}</strong>
        </div>
        <div class="meta">
          <span>${{r.width}}&times;${{r.height}}</span>
          <span>Diff: <b>${{(r.mismatch_ratio*100).toFixed(3)}}%</b> (${{r.diff_pixels}} px)</span>
          <span>AA ignored: ${{r.aa_pixels_ignored}}</span>
          <span>SSIM: <b>${{r.ssim.toFixed(4)}}</b></span>
        </div>
      </div>
      <div class="modes">
        <button class="pill active" onclick="showMode(${{idx}},'sbs',this)">Side-by-Side</button>
        ${{hasPair ? `<button class="pill" onclick="showMode(${{idx}},'wipe',this)">Wipe Slider</button>
          <button class="pill" onclick="showMode(${{idx}},'onion',this)">Onion-Skin</button>
          <button class="pill" onclick="showMode(${{idx}},'blink',this)">Blink Compare</button>` : ''}}
      </div>
      <div class="stage" id="stage-${{idx}}"></div>
      ${{r.status === 'failed' || r.status === 'missing_baseline' ? `<div style="padding:0 16px 14px"><code class="cmd">ferroui-auto golden approve --results golden_results.json --baselines ${{REPORT.baselines_dir}} --filter ${{r.name}}</code></div>` : ''}}
    `;
    list.appendChild(el);
    showMode(idx, 'sbs', el.querySelector('.modes .pill'));
  }});
}}

renderKpis();
render();
</script>
</body>
</html>"#,
        platform = report.platform,
        mode = report.mode,
        data_json = data_json,
    )
}

fn xml_escape_attr(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            '\n' | '\r' | '\t' => out.push(' '),
            c if (c as u32) < 0x20 => {}
            c => out.push(c),
        }
    }
    out
}

fn sanitize_golden_name(raw: &str) -> String {
    let mut out = String::with_capacity(raw.len());
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.') {
            out.push(ch);
        } else {
            out.push('_');
        }
    }
    let trimmed = out.trim_matches('_');
    if trimmed.is_empty() {
        "golden".to_owned()
    } else {
        trimmed.to_owned()
    }
}

// =============================================================================
// Pure-Rust FIPS 180-4 SHA-256 (zero external crate dependencies)
// =============================================================================

pub fn sha256_hex(data: &[u8]) -> String {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4,
        0xab1c5ed5, 0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe,
        0x9bdc06a7, 0xc19bf174, 0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f,
        0x4a7484aa, 0x5cb0a9dc, 0x76f988da, 0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7,
        0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967, 0x27b70a85, 0x2e1b2138, 0x4d2c6dfc,
        0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85, 0xa2bfe8a1, 0xa81a664b,
        0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070, 0x19a4c116,
        0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7,
        0xc67178f2,
    ];
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let bit_len = (data.len() as u64) * 8;
    let mut padded = Vec::with_capacity(data.len() + 72);
    padded.extend_from_slice(data);
    padded.push(0x80);
    while (padded.len() % 64) != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in padded.as_chunks::<64>().0 {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);
            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }

    let mut hex = String::with_capacity(64);
    for word in h {
        hex.push_str(&format!("{word:08x}"));
    }
    hex
}
