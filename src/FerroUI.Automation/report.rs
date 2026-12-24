//! Structured test reporting: JSON, JUnit XML, and self-contained interactive HTML reports
//! with embedded/linked screenshots, annotated videos, visual audit findings, and timelines.

use crate::error::Result;
use crate::protocol::VisualFindingDto;
use serde::{Deserialize, Serialize};
use std::path::Path;

/// Outcome of a single test case.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CaseStatus {
    Passed,
    Failed,
    Skipped,
}

/// Media artifact (screenshot, annotated screenshot, diff, APNG/MP4 video) attached to a test case.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ArtifactRef {
    pub kind: String,
    pub label: String,
    pub path: String,
}

/// Single step recorded inside a test case.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StepRecord {
    pub name: String,
    pub duration_ms: u64,
    pub ok: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub detail: Option<String>,
}

/// Result of a single test case.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CaseReport {
    pub name: String,
    pub category: String,
    pub status: CaseStatus,
    pub duration_ms: u64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    #[serde(default)]
    pub distinct_colors: Option<usize>,
    #[serde(default)]
    pub steps: Vec<StepRecord>,
    #[serde(default)]
    pub artifacts: Vec<ArtifactRef>,
    #[serde(default)]
    pub findings: Vec<VisualFindingDto>,
}

/// Top-level report for an automation run on one platform/driver.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct TestReport {
    pub title: String,
    pub platform: String,
    pub driver: String,
    pub total_duration_ms: u64,
    pub cases: Vec<CaseReport>,
}

impl TestReport {
    pub fn new(title: impl Into<String>, platform: impl Into<String>, driver: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            platform: platform.into(),
            driver: driver.into(),
            total_duration_ms: 0,
            cases: Vec::new(),
        }
    }

    pub fn push(&mut self, case: CaseReport) {
        self.total_duration_ms = self.total_duration_ms.saturating_add(case.duration_ms);
        self.cases.push(case);
    }

    pub fn passed_count(&self) -> usize {
        self.cases.iter().filter(|c| c.status == CaseStatus::Passed).count()
    }

    pub fn failed_count(&self) -> usize {
        self.cases.iter().filter(|c| c.status == CaseStatus::Failed).count()
    }

    pub fn skipped_count(&self) -> usize {
        self.cases.iter().filter(|c| c.status == CaseStatus::Skipped).count()
    }

    /// Writes machine-readable JSON report.
    pub fn write_json(&self, path: impl AsRef<Path>) -> Result<()> {
        let path = path.as_ref();
        ensure_parent(path)?;
        std::fs::write(path, serde_json::to_string_pretty(self)?)?;
        Ok(())
    }

    /// Writes JUnit XML compatible with GitHub Actions and standard CI test viewers.
    pub fn write_junit_xml(&self, path: impl AsRef<Path>) -> Result<()> {
        let path = path.as_ref();
        ensure_parent(path)?;
        let mut xml = String::new();
        xml.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
        xml.push_str(&format!(
            "<testsuite name=\"{}\" tests=\"{}\" failures=\"{}\" skipped=\"{}\" time=\"{:.3}\">\n",
            escape_xml(&format!("{} [{}]", self.title, self.platform)),
            self.cases.len(),
            self.failed_count(),
            self.skipped_count(),
            self.total_duration_ms as f64 / 1000.0
        ));
        for case in &self.cases {
            xml.push_str(&format!(
                "  <testcase classname=\"{}\" name=\"{}\" time=\"{:.3}\"",
                escape_xml(&case.category),
                escape_xml(&case.name),
                case.duration_ms as f64 / 1000.0
            ));
            match case.status {
                CaseStatus::Passed => xml.push_str(" />\n"),
                CaseStatus::Skipped => {
                    xml.push_str(">\n    <skipped />\n  </testcase>\n");
                }
                CaseStatus::Failed => {
                    let msg = case.error.as_deref().unwrap_or("test failed");
                    xml.push_str(&format!(
                        ">\n    <failure message=\"{}\">{}</failure>\n  </testcase>\n",
                        escape_xml(msg),
                        escape_xml(msg)
                    ));
                }
            }
        }
        xml.push_str("</testsuite>\n");
        std::fs::write(path, xml)?;
        Ok(())
    }

    /// Writes a self-contained interactive HTML report with search/filter, media gallery,
    /// visual audit table, and step timeline.
    pub fn write_html(&self, path: impl AsRef<Path>) -> Result<()> {
        let path = path.as_ref();
        ensure_parent(path)?;
        let passed = self.passed_count();
        let failed = self.failed_count();
        let skipped = self.skipped_count();
        let total = self.cases.len();
        let mut rows = String::new();
        for case in &self.cases {
            let status_class = match case.status {
                CaseStatus::Passed => "pass",
                CaseStatus::Failed => "fail",
                CaseStatus::Skipped => "skip",
            };
            let status_label = match case.status {
                CaseStatus::Passed => "PASS",
                CaseStatus::Failed => "FAIL",
                CaseStatus::Skipped => "SKIP",
            };
            let mut details = String::new();
            if let Some(err) = &case.error {
                details.push_str(&format!("<pre class=\"err\">{}</pre>", escape_html(err)));
            }
            if !case.steps.is_empty() {
                details.push_str("<ul class=\"steps\">");
                for step in &case.steps {
                    let mark = if step.ok { "&#10003;" } else { "&#10007;" };
                    let extra = step
                        .detail
                        .as_ref()
                        .map(|d| format!(" — {}", escape_html(d)))
                        .unwrap_or_default();
                    details.push_str(&format!(
                        "<li class=\"{}\">{mark} <strong>{}</strong> ({} ms){extra}</li>",
                        if step.ok { "step-ok" } else { "step-err" },
                        escape_html(&step.name),
                        step.duration_ms
                    ));
                }
                details.push_str("</ul>");
            }
            if !case.artifacts.is_empty() {
                details.push_str("<div class=\"media\">");
                for art in &case.artifacts {
                    let href = escape_html(&art.path);
                    let label = escape_html(&art.label);
                    if art.path.ends_with(".mp4") || art.path.ends_with(".webm") {
                        details.push_str(&format!(
                            "<figure><video controls muted playsinline src=\"{href}\"></video><figcaption>{label}</figcaption></figure>"
                        ));
                    } else {
                        details.push_str(&format!(
                            "<figure><a href=\"{href}\" target=\"_blank\"><img loading=\"lazy\" src=\"{href}\" alt=\"{label}\"></a><figcaption>{label}</figcaption></figure>"
                        ));
                    }
                }
                details.push_str("</div>");
            }
            if !case.findings.is_empty() {
                details.push_str(&format!(
                    "<p class=\"findings\">Visual audit findings: {}</p>",
                    case.findings.len()
                ));
            }
            let colors_str = case
                .distinct_colors
                .map(|c| c.to_string())
                .unwrap_or_else(|| "-".to_owned());
            rows.push_str(&format!(
                "<tr data-status=\"{status_class}\"><td><span class=\"badge {status_class}\">{status_label}</span></td>\
                 <td>{}</td><td><details><summary>{}</summary>{details}</details></td>\
                 <td>{colors_str}</td><td>{} ms</td></tr>\n",
                escape_html(&case.category),
                escape_html(&case.name),
                case.duration_ms
            ));
        }

        let html = format!(
            "<!doctype html>\n<html lang=\"en\"><head><meta charset=\"utf-8\">\n\
             <title>{title} ({platform})</title>\n\
             <style>\n\
             :root{{--bg:#0f172a;--card:#1e293b;--fg:#e2e8f0;--muted:#94a3b8;--pass:#22c55e;--fail:#ef4444;--skip:#f59e0b;--border:#334155}}\n\
             body{{margin:0;padding:24px;font:14px/1.5 -apple-system,BlinkMacSystemFont,Segoe UI,Roboto,sans-serif;background:var(--bg);color:var(--fg)}}\n\
             h1{{margin:0 0 4px;font-size:22px}} .sub{{color:var(--muted);margin-bottom:16px}}\n\
             .cards{{display:grid;grid-template-columns:repeat(auto-fit,minmax(140px,1fr));gap:12px;margin-bottom:18px}}\n\
             .card{{background:var(--card);border:1px solid var(--border);border-radius:10px;padding:12px 16px}}\n\
             .card .num{{font-size:24px;font-weight:700}} .card .lbl{{color:var(--muted);font-size:12px}}\n\
             .toolbar{{display:flex;gap:8px;margin-bottom:12px}} .toolbar input,.toolbar button{{background:var(--card);color:var(--fg);border:1px solid var(--border);border-radius:6px;padding:6px 10px}}\n\
             table{{width:100%;border-collapse:collapse;background:var(--card);border-radius:10px;overflow:hidden}}\n\
             th,td{{text-align:left;padding:8px 12px;border-bottom:1px solid var(--border);vertical-align:top}}\n\
             th{{color:var(--muted);font-weight:600;font-size:12px;text-transform:uppercase}}\n\
             .badge{{display:inline-block;padding:2px 8px;border-radius:999px;font-size:11px;font-weight:700}}\n\
             .badge.pass{{background:rgba(34,197,94,.2);color:var(--pass)}} .badge.fail{{background:rgba(239,68,68,.2);color:var(--fail)}} .badge.skip{{background:rgba(245,158,11,.2);color:var(--skip)}}\n\
             .err{{background:#450a0a;color:#fecaca;padding:8px;border-radius:6px;white-space:pre-wrap}}\n\
             .steps{{margin:6px 0;padding-left:18px}} .step-ok{{color:#86efac}} .step-err{{color:#fca5a5}}\n\
             .media{{display:flex;flex-wrap:wrap;gap:10px;margin-top:8px}} figure{{margin:0;max-width:340px}}\n\
             img,video{{max-width:100%;border-radius:6px;border:1px solid var(--border)}} figcaption{{color:var(--muted);font-size:12px}}\n\
             </style></head><body>\n\
             <h1>{title}</h1>\n\
             <div class=\"sub\">Platform: <strong>{platform}</strong> &middot; Driver: <strong>{driver}</strong> &middot; Duration: <strong>{secs:.2}s</strong></div>\n\
             <div class=\"cards\">\n\
             <div class=\"card\"><div class=\"num\">{total}</div><div class=\"lbl\">Total Cases</div></div>\n\
             <div class=\"card\"><div class=\"num\" style=\"color:var(--pass)\">{passed}</div><div class=\"lbl\">Passed</div></div>\n\
             <div class=\"card\"><div class=\"num\" style=\"color:var(--fail)\">{failed}</div><div class=\"lbl\">Failed</div></div>\n\
             <div class=\"card\"><div class=\"num\" style=\"color:var(--skip)\">{skipped}</div><div class=\"lbl\">Skipped</div></div>\n\
             </div>\n\
             <div class=\"toolbar\"><input id=\"q\" placeholder=\"Filter cases...\" oninput=\"flt()\">\
             <button onclick=\"setF('all')\">All</button><button onclick=\"setF('pass')\">Passed</button><button onclick=\"setF('fail')\">Failed</button></div>\n\
             <table><thead><tr><th>Status</th><th>Category</th><th>Case</th><th>Colors</th><th>Duration</th></tr></thead><tbody id=\"tb\">\n\
             {rows}</tbody></table>\n\
             <script>let st='all';function setF(s){{st=s;flt();}}function flt(){{const q=document.getElementById('q').value.toLowerCase();\
             for(const r of document.querySelectorAll('#tb tr')){{const ok=(st==='all'||r.dataset.status===st)&&r.textContent.toLowerCase().includes(q);\
             r.style.display=ok?'':'none';}}}}</script></body></html>\n",
            title = escape_html(&self.title),
            platform = escape_html(&self.platform),
            driver = escape_html(&self.driver),
            secs = self.total_duration_ms as f64 / 1000.0,
        );
        std::fs::write(path, html)?;
        Ok(())
    }
}

fn ensure_parent(path: &Path) -> Result<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    Ok(())
}

fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn escape_xml(s: &str) -> String {
    escape_html(s).replace('\'', "&apos;")
}
