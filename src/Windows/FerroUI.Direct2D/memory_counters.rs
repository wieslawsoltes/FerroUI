//! The statistics of the backend ([`statistics`](crate::statistics)) as labelled counters of the
//! memory diagnostics (#1909): the developer tools show them in the category `Direct2D`.
//!
//! The values count operations since the process started (surface allocations, draws, uploads,
//! imports, copies, errors); read twice, around a scenario, they tell what the scenario made.

use ferroui_rendering_contracts::diagnostics::{MemoryCounter, MemoryDiagnostics};

/// The labels of the slots of [`statistics`](crate::statistics), in their order.
const NAMES: [&str; 12] = [
    "Surface allocations",
    "Path draws",
    "Image draws",
    "Presents",
    "Readbacks",
    "Image uploads",
    "Texture imports",
    "GPU copies",
    "Errors",
    "Completed media reads",
    "Compute dispatches",
    "Compute pixels",
];

/// The counters of the values of the statistics, labelled.
fn labelled(values: [u64; 12]) -> Vec<MemoryCounter> {
    NAMES.iter().zip(values).map(|(name, value)| MemoryCounter::count("Direct2D", *name, value)).collect()
}

fn memory_counters() -> Vec<MemoryCounter> {
    labelled(crate::statistics())
}

/// Adds the statistics to the memory diagnostics, once (when the backend is set up).
#[inline(always)]
pub(crate) fn register() {
    if MemoryDiagnostics::ENABLED {
        MemoryDiagnostics::register_source(memory_counters);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_slot_of_the_statistics_has_its_label() {
        let mut values = [0; 12];
        for (index, value) in values.iter_mut().enumerate() {
            *value = index as u64 + 1;
        }
        let counters = labelled(values);
        assert_eq!(12, counters.len());
        assert_eq!("Direct2D.Surface allocations", counters[0].key());
        assert_eq!(1, counters[0].value);
        assert_eq!("Direct2D.Image uploads", counters[5].key());
        assert_eq!(6, counters[5].value);
        assert_eq!("Direct2D.Compute pixels", counters[11].key());
        assert_eq!(12, counters[11].value);
    }
}
