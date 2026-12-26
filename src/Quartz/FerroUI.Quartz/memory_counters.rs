//! The Metal statistics of the backend ([`metal_statistics`](crate::metal_statistics) and
//! [`metal_submission_count`](crate::metal_submission_count)) as labelled counters of the memory
//! diagnostics (#1909): the developer tools show them in the category `Quartz Metal`.
//!
//! The values count operations since the process started; read twice, around a scenario, they
//! tell what the scenario made. Reading them finishes the GPU work submitted so far (the native
//! statistics include the errors of everything submitted before), so they are read on demand
//! only: when the counters are read.

use ferroui_rendering_contracts::diagnostics::{MemoryCounter, MemoryDiagnostics};

/// The labels of the slots of the native statistics, in their order.
const NAMES: [&str; 9] = [
    "Surfaces",
    "Paint operations",
    "Image operations",
    "Presentations",
    "Readbacks",
    "Image uploads",
    "Command buffer errors",
    "Submitted command buffers",
    "Intermediate textures",
];

/// The counters of the values of the statistics, labelled.
fn labelled(values: [u64; 9]) -> Vec<MemoryCounter> {
    NAMES.iter().zip(values).map(|(name, value)| MemoryCounter::count("Quartz Metal", *name, value)).collect()
}

fn memory_counters() -> Vec<MemoryCounter> {
    let mut values = [0; 9];
    // SAFETY: the native function writes at most `values.len()` slots.
    unsafe { crate::ffi::qm_statistics(values.as_mut_ptr(), values.len()) };
    labelled(values)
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
        let mut values = [0; 9];
        for (index, value) in values.iter_mut().enumerate() {
            *value = index as u64 + 1;
        }
        let counters = labelled(values);
        assert_eq!(9, counters.len());
        assert_eq!("Quartz Metal.Surfaces", counters[0].key());
        assert_eq!("Quartz Metal.Image uploads", counters[5].key());
        assert_eq!(6, counters[5].value);
        assert_eq!("Quartz Metal.Intermediate textures", counters[8].key());
        assert_eq!(9, counters[8].value);
    }
}
