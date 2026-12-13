//! The coverage report: how much of the public API of each crate the C ABI reaches, and what is
//! left, with the reason of every item that is not generated (`ferroui-capi-gen coverage`). The
//! coverage gate of a later stack reads the same numbers.

use crate::items::Status;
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_share_leaves_the_excluded_items_out() {
        assert_eq!(percent(50, 120, 20), "50.0");
        assert_eq!(percent(0, 0, 0), "100.0");
    }
}
