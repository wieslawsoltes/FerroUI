//! Reports whether the linked Skia build carries FerroUI's Graphite Metal ownership fix (#622).

/// Whether the Skia build carries FerroUI's Graphite Metal ownership fix (#622).
///
/// Returns `None` when this build does not compile the Graphite Metal backend.
pub fn graphite_metal_ownership_fixed() -> Option<bool> {
    #[cfg(ferro_skia_has_graphite)]
    {
        ferroui_skia_graphite::graphite_metal_ownership_fixed()
    }
    #[cfg(not(ferro_skia_has_graphite))]
    {
        None
    }
}
