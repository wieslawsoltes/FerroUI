//! Studio MCP entry points for the same checked breakpoint review used by stage cards.
use super::{
    bounded_string, integer, needs_input, report, s, text, DesignerWorkspace, Permissions, Rc,
};
use crate::BreakpointChange;
use serde_json::{json, Value};

const READ: &str = "designer_preview_stage_breakpoints";
const EDIT: &str = "designer_preview_stage_breakpoint_edit";
const COMPARE: &str = "designer_preview_stage_breakpoint_compare";

pub(super) fn handles(name: &str) -> bool {
    matches!(name, READ | EDIT | COMPARE)
}

pub(super) fn tools() -> [Value; 3] {
    [
        s::tool(READ, "Read responsive declarations, native outcomes, and XAML state setter overrides from a current mounted stage. Returns authored, effective and base values with origins, source links, and available viewport probe sizes.",
            s::object(json!({"stage":s::id(),"expected_epoch":s::id()}), &["stage", "expected_epoch"]), false),
        edit_tool(EDIT, "Apply one reviewed breakpoint field or an editable XAML state setter override to the owning buffer. Pass the field or override ID, current stage epoch, and model from designer_preview_stage_breakpoints. The edit takes one Undo step.", true),
        edit_tool(COMPARE, "Add below, at and above viewport probes from a reviewed breakpoint field. Keeps the base stage's other sizes, theme, data fixture and environment choices.", false),
    ]
}

fn edit_tool(name: &str, description: &str, value: bool) -> Value {
    let mut properties = json!({"stage":s::id(), "expected_epoch":s::id(),
        "expected_model":bounded_string(16), "rule":bounded_string(64), "field":bounded_string(128)});
    let mut required = vec!["stage", "expected_epoch", "expected_model", "rule", "field"];
    if value {
        properties["value"] = bounded_string(512);
        required.push("value");
    }
    s::tool(name, description, s::object(properties, &required), true)
}

pub(super) fn call(
    workspace: &Rc<DesignerWorkspace>,
    name: &str,
    args: &Value,
    permissions: Permissions,
) -> Result<Value, String> {
    let id = integer(args, "stage")?;
    let epoch = integer(args, "expected_epoch")?;
    if name == READ {
        return serde_json::to_value(workspace.preview_stage_breakpoint_review(id, epoch)?)
            .map_err(|error| error.to_string());
    }
    if !permissions.allow_property_writes
        || (needs_input(workspace, name, args)? && !permissions.allow_input)
    {
        return Err(
            "Breakpoint edits require write permission and permission for any affected Live stage"
                .into(),
        );
    }
    let rule = text(args, "rule")?;
    let field = text(args, "field")?;
    let expected_model = text(args, "expected_model")?;
    if name == EDIT {
        workspace.edit_preview_stage_breakpoint(
            id,
            epoch,
            &BreakpointChange {
                rule,
                field,
                value: text(args, "value")?,
                expected_model,
            },
        )?;
    } else {
        workspace.compare_preview_stage_breakpoint(id, epoch, &expected_model, &rule, &field)?;
    }
    report(workspace, &json!({}))
}
