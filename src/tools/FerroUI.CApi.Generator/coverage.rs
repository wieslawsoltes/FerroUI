//! The coverage report: how much of the public API of each crate the C ABI reaches, and what is
//! left, with the reason of every item that is not generated (`ferroui-capi-gen coverage`). The
//! coverage gate of a later stack reads the same numbers.

use crate::items::Status;
use crate::json::Json;
use crate::model::Extraction;
use std::fmt::Write as _;

/// The share of the items the ABI reaches (generated or covered) among those that can cross
/// (every item but the excluded ones), in percent with one decimal.
pub fn percent(reached: usize, total: usize, excluded: usize) -> String {
    let crossing = total.saturating_sub(excluded);
    if crossing == 0 {
        return "100.0".to_string();
    }
    format!("{:.1}", reached as f64 * 100.0 / crossing as f64)
}

/// The report as text: one line per crate, the totals and the totals by kind; with `list`, the
/// items whose status is in `statuses` with their reasons.
pub fn report(
    extraction: &Extraction,
    only_crate: Option<&str>,
    list: Option<&[Status]>,
) -> String {
    let mut out = String::new();
    let _ = writeln!(
        out,
        "{:<44} {:>7} {:>9} {:>8} {:>10} {:>8} {:>8} {:>7}",
        "crate", "items", "generated", "covered", "exportable", "pending", "excluded", "reached"
    );
    let mut totals = [0usize; 6];
    for (index, api) in extraction.workspace.crates.iter().enumerate() {
        if only_crate.is_some_and(|name| name != api.info.ident) {
            continue;
        }
        let items = &extraction.items[index];
        let count = |status: Status| {
            items
                .iter()
                .filter(|(_, item)| item.status == status)
                .count()
        };
        let row = [
            items.len(),
            count(Status::Generated),
            count(Status::Covered),
            count(Status::Exportable),
            count(Status::Pending),
            count(Status::Excluded),
        ];
        for (total, value) in totals.iter_mut().zip(row) {
            *total += value;
        }
        let _ = writeln!(
            out,
            "{:<44} {:>7} {:>9} {:>8} {:>10} {:>8} {:>8} {:>6}%",
            api.info.ident,
            row[0],
            row[1],
            row[2],
            row[3],
            row[4],
            row[5],
            percent(row[1] + row[2], row[0], row[5])
        );
    }
    let _ = writeln!(
        out,
        "{:<44} {:>7} {:>9} {:>8} {:>10} {:>8} {:>8} {:>6}%",
        "total",
        totals[0],
        totals[1],
        totals[2],
        totals[3],
        totals[4],
        totals[5],
        percent(totals[1] + totals[2], totals[0], totals[5])
    );
    let (_, by_kind) = extraction.totals();
    let _ = writeln!(out, "\nby kind:");
    for (kind, statuses) in by_kind {
        let parts: Vec<String> = Status::ALL
            .iter()
            .filter_map(|status| {
                statuses
                    .get(status.name())
                    .map(|count| format!("{} {count}", status.name()))
            })
            .collect();
        let _ = writeln!(out, "  {kind:<16} {}", parts.join(", "));
    }
    if let Some(statuses) = list {
        let _ = writeln!(out);
        for (index, api) in extraction.workspace.crates.iter().enumerate() {
            if only_crate.is_some_and(|name| name != api.info.ident) {
                continue;
            }
            for (id, item) in &extraction.items[index] {
                if statuses.contains(&item.status) {
                    let _ = writeln!(
                        out,
                        "{id}\t{}\t{}\t{}\t{}",
                        item.status.name(),
                        item.kind,
                        item.path,
                        item.reason
                    );
                }
            }
        }
    }
    out
}

/// Machine-readable coverage report for `scripts/capi/coverage_gate.py` and CI artifacts (#2103).
pub fn report_json(extraction: &Extraction, only_crate: Option<&str>) -> Json {
    let mut totals = [0usize; 6];
    let mut crates = Vec::new();
    let mut uncovered = Vec::new();
    let mut excluded_without_reason = Vec::new();

    for (index, api) in extraction.workspace.crates.iter().enumerate() {
        if only_crate.is_some_and(|name| name != api.info.ident) {
            continue;
        }
        let items = &extraction.items[index];
        let count = |status: Status| {
            items
                .iter()
                .filter(|(_, item)| item.status == status)
                .count()
        };
        let row = [
            items.len(),
            count(Status::Generated),
            count(Status::Covered),
            count(Status::Exportable),
            count(Status::Pending),
            count(Status::Excluded),
        ];
        for (total, value) in totals.iter_mut().zip(row) {
            *total += value;
        }
        crates.push(
            Json::object()
                .with("crate", &api.info.ident)
                .with("package", &api.info.package)
                .with("dir", &api.info.dir)
                .with("items", row[0])
                .with("generated", row[1])
                .with("covered", row[2])
                .with("exportable", row[3])
                .with("pending", row[4])
                .with("excluded", row[5])
                .with("reached_percent", percent(row[1] + row[2], row[0], row[5])),
        );
        for (_, item) in items {
            match item.status {
                Status::Exportable | Status::Pending => {
                    uncovered.push(
                        Json::object()
                            .with("crate", &api.info.ident)
                            .with("kind", item.kind)
                            .with("path", &item.path)
                            .with("status", item.status.name())
                            .with("reason", &item.reason)
                            .with_some("deprecated", item.deprecated)
                            .with_some("cfg", item.cfg.clone()),
                    );
                }
                Status::Excluded if item.reason.trim().is_empty() => {
                    excluded_without_reason.push(
                        Json::object()
                            .with("crate", &api.info.ident)
                            .with("kind", item.kind)
                            .with("path", &item.path),
                    );
                }
                _ => {}
            }
        }
    }

    let (_, by_kind_counts) = extraction.totals();
    let mut by_kind = Json::object();
    for (kind, statuses) in by_kind_counts {
        let mut entry = Json::object();
        for status in Status::ALL {
            if let Some(&value) = statuses.get(status.name()) {
                entry.set(status.name(), value);
            }
        }
        by_kind.set(kind, entry);
    }

    let summary = Json::object()
        .with("items", totals[0])
        .with("generated", totals[1])
        .with("covered", totals[2])
        .with("exportable", totals[3])
        .with("pending", totals[4])
        .with("excluded", totals[5])
        .with(
            "reached_percent",
            percent(totals[1] + totals[2], totals[0], totals[5]),
        );

    Json::object()
        .with("format", 1i64)
        .with("totals", summary)
        .with("by_kind", by_kind)
        .with("crates", Json::Array(crates))
        .with("uncovered", Json::Array(uncovered))
        .with(
            "excluded_without_reason",
            Json::Array(excluded_without_reason),
        )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_share_leaves_the_excluded_items_out() {
        assert_eq!(percent(50, 120, 20), "50.0");
        assert_eq!(percent(0, 0, 0), "100.0");
        assert_eq!(percent(100, 120, 20), "100.0");
    }
}
