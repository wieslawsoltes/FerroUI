//! Author only the Canvas axes needed to preserve each measured child.
use crate::layout_property::{LayoutTarget, RustLayoutMap, RustSource};
use crate::unwrap_canvas_geometry::CanvasAnchors;
use crate::DesignerSession;
use ferroui_base::FerroProperty;
use ferroui_controls::Canvas;
use ferroui_designer_core::{Edit, NodeId};
use ferroui_designer_tools::plan_layout_attributes;
use serde::Serialize;

#[derive(PartialEq, Serialize)]
pub(crate) struct UnwrapAnchorEdit {
    pub(crate) node: NodeId,
    pub(crate) label: String,
    pub(crate) property: String,
    pub(crate) value: Option<String>,
}

pub(crate) fn plan(
    session: &DesignerSession,
    anchors: Vec<CanvasAnchors>,
    rust: Option<RustSource<'_>>,
) -> Result<(Vec<Edit>, Vec<UnwrapAnchorEdit>), String> {
    let rust = rust.map(RustLayoutMap::new);
    let mut edits = Vec::new();
    let mut report = Vec::new();
    for anchor in anchors {
        let target = LayoutTarget::find(session, anchor.node, rust.as_ref())?
            .ok_or("A promoted control has no current native Canvas property model")?;
        let mut writes = Vec::new();
        let mut removals = Vec::new();
        for (value, leading, trailing) in [
            (
                anchor.left,
                ("Canvas.Left", Canvas::left_property().as_property()),
                ("Canvas.Right", Canvas::right_property().as_property()),
            ),
            (
                anchor.top,
                ("Canvas.Top", Canvas::top_property().as_property()),
                ("Canvas.Bottom", Canvas::bottom_property().as_property()),
            ),
        ] {
            let Some(value) = value else { continue };
            plan_axis(
                &target,
                value,
                leading,
                trailing,
                &mut writes,
                &mut removals,
            )?;
        }
        let mut source = plan_layout_attributes(session.document(), anchor.node, &writes)
            .map_err(|error| error.to_string())?;
        source.extend(removals);
        let label = crate::flow_layout_review::geometry::label(session.document(), anchor.node);
        report.extend(source.iter().filter_map(|edit| match edit {
            Edit::SetAttribute { node, name, value } if !name.starts_with("xmlns:") => {
                Some(UnwrapAnchorEdit {
                    node: *node,
                    label: label.clone(),
                    property: name.clone(),
                    value: Some(value.clone()),
                })
            }
            Edit::RemoveAttribute { node, name } => Some(UnwrapAnchorEdit {
                node: *node,
                label: label.clone(),
                property: name.clone(),
                value: None,
            }),
            _ => None,
        }));
        edits.extend(source);
    }
    Ok((edits, report))
}

fn plan_axis(
    target: &LayoutTarget<'_>,
    value: f64,
    leading: (&str, &'static FerroProperty),
    trailing: (&str, &'static FerroProperty),
    writes: &mut Vec<(String, String)>,
    removals: &mut Vec<Edit>,
) -> Result<(), String> {
    target.check_property(leading.1, leading.0)?;
    target.check_property(trailing.1, trailing.0)?;
    let name = target
        .writable_attribute(leading.1)?
        .map_or(leading.0, |attribute| attribute.name.as_str());
    writes.push((name.into(), value.to_string()));
    if let Some(attribute) = target.writable_attribute(trailing.1)? {
        removals.push(Edit::RemoveAttribute {
            node: target.node,
            name: attribute.name.clone(),
        });
    }
    Ok(())
}
