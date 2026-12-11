use super::{decode, number, schema as s};
use crate::canvas_marquee::{MarqueeMode, marquee_selection};
use crate::{DesignerSession, NodeId, PreviewStatus};
use ferroui_base::Point;
use serde_json::{Value, json};
use std::collections::BTreeSet;

pub(super) const NAME: &str = "designer_marquee";
const MAX_SELECTION: usize = 128;

pub(super) fn tool() -> Value {
    let point = s::object(json!({"x":s::number(),"y":s::number()}), &["x", "y"]);
    s::tool(
        NAME,
        "Compute an ordered selection from a directional rectangle in artboard coordinates. Left-to-right requires full containment, right-to-left selects intersections. The current selection stays in place.",
        s::object(
            json!({"start":point,"end":point,"mode":{"enum":["replace","add","toggle","subtract"]},
                "initial":s::array(s::id(), MAX_SELECTION)}),
            &["start", "end", "mode", "initial"],
        ),
        false,
    )
}

pub(super) fn call(session: &DesignerSession, args: &Value) -> Result<Value, String> {
    if !session.authored_is_valid()
        || !matches!(session.preview_status(), PreviewStatus::Ready { revision }
            if *revision == session.document().revision())
    {
        return Err("Wait for the current design preview before selecting layers".into());
    }
    let start = point(&args["start"])?;
    let end = point(&args["end"])?;
    if !(start.x - end.x).is_finite() || !(start.y - end.y).is_finite() {
        return Err("The selection rectangle must be finite".into());
    }
    let mode: MarqueeMode = decode(args, "mode")?;
    let initial: Vec<NodeId> = decode(args, "initial")?;
    let ast = session.document().ast();
    let mut distinct = BTreeSet::new();
    if initial
        .iter()
        .any(|&id| !distinct.insert(id) || !ast.node(id).is_some_and(|node| node.is_element()))
    {
        return Err("Select distinct authored nodes from the current frame".into());
    }
    let artboard = session.preview_host().upcast();
    let nodes = marquee_selection(session, &artboard, start, end, &initial, mode);
    if nodes.len() > MAX_SELECTION {
        return Err(format!(
            "The selection exceeds {MAX_SELECTION} authored nodes"
        ));
    }
    Ok(json!({ "nodes": nodes }))
}

fn point(value: &Value) -> Result<Point, String> {
    Ok(Point::new(number(value, "x")?, number(value, "y")?))
}

#[cfg(test)]
#[path = "mcp_marquee_tests.rs"]
mod tests;
