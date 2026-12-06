use crate::DesignerSession;
use ferroui_designer_core::{Document, Edit};
use ferroui_designer_rsx::{RsxChildEdit, RsxProjection};

impl DesignerSession {
    /// Publish Grid definition or cell edits as one ordinary source transaction.
    pub(crate) fn apply_grid_source(
        &mut self,
        label: &str,
        edits: Vec<Edit>,
    ) -> Result<(), String> {
        if edits.is_empty() {
            return Ok(());
        }
        if let Some(rust) = &self.rust {
            let plan = plan_rust_grid_edit(self.document(), &rust.projection()?, label, edits)?;
            if let Some((plan, draft)) = plan {
                let change = self
                    .commit_rust_child_edit(label, plan, &draft)
                    .map_err(|error| error.to_string())?;
                if !change.is_empty() {
                    self.changed(true);
                }
            }
        } else {
            self.apply(label, edits)
                .map_err(|error| error.to_string())?;
        }
        Ok(())
    }
}

pub(crate) fn plan_rust_grid_edit(
    document: &Document,
    projection: &RsxProjection<'_>,
    label: &str,
    edits: Vec<Edit>,
) -> Result<Option<(RsxChildEdit, Document)>, String> {
    let mut candidate = document.snapshot_without_history();
    let change = candidate
        .apply(label, edits.clone())
        .map_err(|error| error.to_string())?;
    if change.is_empty() {
        return Ok(None);
    }
    // The Rust layout planner merges insertions at a common anchor and validates
    // the complete draft while preserving opaque expressions and source trivia.
    let plan = projection.plan_child_edit(document, &candidate, &edits, None)?;
    Ok(Some((plan, candidate)))
}
