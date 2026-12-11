use super::{DesignerMcp, decode, ensure_revision, number, schema as s, state, text};
use crate::DesignerSession;
use crate::arrangement::{ArrangementOperation, CheckedArrangement};
use crate::layout_property::RustSource;
use ferroui_designer_core::{Edit, NodeId};
use ferroui_designer_rsx::{RsxChildEdit, RsxProjection};
use ferroui_mcp::UiToolProvider;
use serde_json::{Value, json};

pub const ARRANGEMENT: &str = "designer_arrangement";
pub const ARRANGEMENT_EDIT: &str = "designer_arrangement_edit";

pub(super) fn tools() -> [Value; 2] {
    let gap = json!({"type":"number","minimum":0});
    let operation = json!({"enum":[
        "gap", "align_left", "align_horizontal_center", "align_right",
        "align_top", "align_vertical_center", "align_bottom",
        "distribute_horizontal", "distribute_vertical", "match_width", "match_height", "match_size"
    ]});
    [
        s::tool(
            ARRANGEMENT,
            "Review alignment, distribution, or size matching for measured Canvas controls. Equal Gaps also supports a fixed native Stack group when every visible authored child is selected.",
            s::object(json!({"operation":operation,"gap":gap}), &[]),
            false,
        ),
        s::tool(
            ARRANGEMENT_EDIT,
            "Apply a reviewed arrangement as one source transaction. Use its operation, model token, current revision, and gap only for equal gaps.",
            s::object(
                json!({"operation":operation,"gap":gap,"expected_model":{"type":"string","maxLength":64},"expected_revision":s::revision()}),
                &["expected_model", "expected_revision"],
            ),
            true,
        ),
    ]
}

fn gap(args: &Value) -> Result<Option<f64>, String> {
    args.get("gap").map(|_| number(args, "gap")).transpose()
}

fn operation(args: &Value) -> Result<ArrangementOperation, String> {
    if args.get("operation").is_some() {
        decode(args, "operation")
    } else {
        Ok(ArrangementOperation::default())
    }
}

pub(super) fn read(session: &DesignerSession, args: &Value) -> Result<Value, String> {
    serde_json::to_value(session.arrangement_model(operation(args)?, gap(args)?)?)
        .map_err(|error| error.to_string())
}

pub(super) fn apply(session: &mut DesignerSession, args: &Value) -> Result<Value, String> {
    ensure_revision(session, args)?;
    session.apply_arrangement(operation(args)?, gap(args)?, &text(args, "expected_model")?)?;
    Ok(state(session))
}

impl DesignerMcp {
    /// Review the accepted editor's explicit selection without changing Studio selection.
    pub fn arrangement_query(
        &self,
        args: &Value,
        selection: &[NodeId],
        rust: Option<(&str, &RsxProjection<'_>)>,
    ) -> Result<Value, String> {
        self.validate(ARRANGEMENT, args)?;
        let owner = self.session()?;
        let session = owner
            .try_borrow()
            .map_err(|_| "Designer is already processing a transaction")?;
        serde_json::to_value(
            session
                .plan_arrangement(selection, operation(args)?, gap(args)?, rust)?
                .report,
        )
        .map_err(|error| error.to_string())
    }

    /// Check the exact accepted arrangement before publishing an editor-owned XAML patch.
    pub fn arrangement_source_plan(
        &self,
        args: &Value,
        selection: &[NodeId],
    ) -> Result<Vec<Edit>, String> {
        Ok(self.checked_arrangement(args, selection, None)?.edits)
    }

    /// Use the same validated plan for mapped editor-owned Rust source.
    pub fn arrangement_rust_plan(
        &self,
        args: &Value,
        selection: &[NodeId],
        source: &str,
        projection: &RsxProjection<'_>,
    ) -> Result<Option<RsxChildEdit>, String> {
        Ok(self
            .checked_arrangement(args, selection, Some((source, projection)))?
            .rust
            .map(|(plan, _)| plan))
    }

    fn checked_arrangement(
        &self,
        args: &Value,
        selection: &[NodeId],
        rust: Option<RustSource<'_>>,
    ) -> Result<CheckedArrangement, String> {
        self.validate(ARRANGEMENT_EDIT, args)?;
        let owner = self.session()?;
        let session = owner
            .try_borrow()
            .map_err(|_| "Designer is already processing a transaction")?;
        ensure_revision(&session, args)?;
        session
            .ensure_writable()
            .map_err(|error| error.to_string())?;
        let checked = session.plan_arrangement(selection, operation(args)?, gap(args)?, rust)?;
        checked.require_model(&text(args, "expected_model")?)?;
        Ok(checked)
    }
}

#[cfg(test)]
#[path = "mcp_arrangement_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "mcp_arrangement_stack_tests.rs"]
mod stack_tests;
