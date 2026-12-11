//! Source-backed layer operations, separate from the editor's local layer masks.
use crate::layer_stacking::LayerStackDirection;
use crate::layout_property::{LayoutTarget, RustLayoutMap, RustSource};
use crate::DesignerSession;
use ferroui_base::Visual;
use ferroui_designer_core::{Edit, NodeId};
use ferroui_designer_rsx::RsxProjection;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[path = "layer_authoring_geometry.rs"]
mod geometry;

#[derive(Clone, Copy, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Action {
    Show,
    Hide,
    Raise,
    Lower,
    Front,
    Back,
}

impl Action {
    const ALL: [Self; 6] = [
        Self::Show,
        Self::Hide,
        Self::Raise,
        Self::Lower,
        Self::Front,
        Self::Back,
    ];

    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Show => "Show in Application",
            Self::Hide => "Hide in Application",
            Self::Raise => "Bring Forward",
            Self::Lower => "Send Backward",
            Self::Front => "Bring to Front",
            Self::Back => "Send to Back",
        }
    }

    fn stacking(self) -> Option<LayerStackDirection> {
        Some(match self {
            Self::Show | Self::Hide => return None,
            Self::Raise => LayerStackDirection::Forward,
            Self::Lower => LayerStackDirection::Backward,
            Self::Front => LayerStackDirection::Front,
            Self::Back => LayerStackDirection::Back,
        })
    }
}

#[derive(Serialize)]
pub(crate) struct Model {
    pub(crate) items: Vec<Item>,
    pub(crate) actions: Vec<ActionAvailability>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Item {
    pub(crate) node: NodeId,
    pub(crate) label: String,
    pub(crate) visibility: Visibility,
    pub(crate) design: DesignState,
    pub(crate) clipped: Option<bool>,
    pub(crate) obscured: Option<bool>,
    pub(crate) z_index: i32,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct Visibility {
    pub(crate) authored: Option<String>,
    pub(crate) visible: bool,
    pub(crate) local_visible: bool,
    pub(crate) hidden_by_ancestor: bool,
    pub(crate) available: bool,
    pub(crate) reason: Option<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct DesignState {
    pub(crate) hidden: bool,
    pub(crate) locked: bool,
    pub(crate) outside_isolation: bool,
}

#[derive(Serialize)]
pub(crate) struct PropertyChange {
    pub(crate) node: NodeId,
    pub(crate) label: String,
    pub(crate) property: String,
    pub(crate) value: String,
}

#[derive(Serialize)]
pub(crate) struct ActionAvailability {
    pub(crate) id: Action,
    pub(crate) label: &'static str,
    pub(crate) reason: Option<String>,
    pub(crate) changes: Vec<PropertyChange>,
    #[serde(skip)]
    edits: Vec<Edit>,
}

impl Model {
    pub(crate) fn edits(&self, action: Action) -> Result<Vec<Edit>, String> {
        let command = self
            .actions
            .iter()
            .find(|command| command.id == action)
            .ok_or("Choose an authored layer action")?;
        if let Some(reason) = &command.reason {
            return Err(reason.clone());
        }
        Ok(command.edits.clone())
    }
}

pub(crate) fn inspect(
    session: &DesignerSession,
    selection: &[NodeId],
    projection: Option<&RsxProjection<'_>>,
) -> Result<Model, String> {
    if selection.is_empty() || selection.iter().collect::<BTreeSet<_>>().len() != selection.len() {
        return Err("Select one or more distinct authored control layers".into());
    }
    let local_projection = if projection.is_none() {
        session
            .rust
            .as_ref()
            .map(|rust| rust.projection())
            .transpose()?
    } else {
        None
    };
    let rust: Option<RustSource<'_>> = projection
        .or(local_projection.as_ref())
        .map(|rsx| (rsx.source(), rsx));
    let map = rust.map(RustLayoutMap::new);
    let targets = selection
        .iter()
        .map(|&node| {
            let target = LayoutTarget::find(session, node, map.as_ref())?
                .ok_or("This layer has no native layout in the active authored scope")?;
            let visual = session
                .preview
                .unique_scenario_visual(node)?
                .ok_or("This layer has no realized native visual")?;
            if target.layout.clone().upcast::<Visual>() != visual {
                return Err("This layer does not resolve to a unique native control".into());
            }
            Ok((target, visual))
        })
        .collect::<Result<Vec<_>, String>>()?;
    let host = session.preview.host.clone().upcast::<Visual>();
    let items = targets
        .iter()
        .map(|(target, visual)| item(target, visual, &host))
        .collect();
    let actions = Action::ALL
        .into_iter()
        .map(|action| {
            let planned = if let Some(direction) = action.stacking() {
                session.plan_layer_stacking(selection, direction, rust)
            } else {
                visibility_edits(&targets, action == Action::Show)
            };
            let result = if session.recording() {
                Err("Stop animation recording before changing authored layers".into())
            } else {
                planned.and_then(|edits| validate_edits(session, action, edits, rust))
            };
            availability(session, action, result)
        })
        .collect();
    Ok(Model { items, actions })
}

pub(crate) fn apply(
    session: &mut DesignerSession,
    selection: &[NodeId],
    action: Action,
) -> Result<(), String> {
    let model = inspect(session, selection, None)?;
    session.apply_layout_source(action.label(), model.edits(action)?)
}

fn item(target: &LayoutTarget<'_>, visual: &Visual, host: &Visual) -> Item {
    let layer = target.session.layer_state(target.node);
    let reason = check_visibility(target).err();
    let (clipped, obscured) = geometry::inspect(visual, host, target.layout.is_arrange_valid());
    Item {
        node: target.node,
        label: label(target.session, target.node),
        visibility: Visibility {
            authored: target.authored(Visual::is_visible_property().as_property(), "IsVisible"),
            visible: visual.is_effectively_visible(),
            local_visible: visual.is_visible(),
            hidden_by_ancestor: visual
                .visual_parent()
                .is_some_and(|parent| !parent.is_effectively_visible()),
            available: reason.is_none(),
            reason,
        },
        design: DesignState {
            hidden: layer.is_hidden(),
            locked: layer.is_locked(),
            outside_isolation: layer.outside_isolation,
        },
        clipped,
        obscured,
        z_index: visual.z_index(),
    }
}

fn check_visibility(target: &LayoutTarget<'_>) -> Result<(), String> {
    target.guard()?;
    target.check_property(Visual::is_visible_property().as_property(), "IsVisible")
}

fn visibility_edits(
    targets: &[(LayoutTarget<'_>, ferroui_base::Ref<Visual>)],
    visible: bool,
) -> Result<Vec<Edit>, String> {
    targets
        .iter()
        .filter(|(_, visual)| visual.is_visible() != visible)
        .map(|(target, _)| {
            check_visibility(target)?;
            let property = Visual::is_visible_property();
            let name = target
                .writable_attribute(property.as_property())?
                .map_or_else(|| "IsVisible".into(), |attribute| attribute.name.clone());
            let value = if visible { "True" } else { "False" }.into();
            Ok(Edit::SetAttribute {
                node: target.node,
                name,
                value,
            })
        })
        .collect()
}

fn validate_edits(
    session: &DesignerSession,
    action: Action,
    edits: Vec<Edit>,
    rust: Option<RustSource<'_>>,
) -> Result<Vec<Edit>, String> {
    if edits.is_empty() {
        return Err(match action {
            Action::Show => "The selected controls are already set to visible",
            Action::Hide => "The selected controls are already set to hidden",
            _ => "The selected layers cannot move farther in this direction",
        }
        .into());
    }
    if let Some((_, projection)) = rust {
        crate::layout_source::plan_rust_layout_edit(
            session.document(),
            projection,
            action.label(),
            edits.clone(),
        )?
        .ok_or("This action makes no change to the authored controls")?;
    } else {
        let mut candidate = session.document().snapshot_without_history();
        candidate
            .apply(action.label(), edits.clone())
            .map_err(|error| error.to_string())?;
    }
    Ok(edits)
}

fn availability(
    session: &DesignerSession,
    action: Action,
    result: Result<Vec<Edit>, String>,
) -> ActionAvailability {
    let (edits, reason) = match result {
        Ok(edits) => (edits, None),
        Err(reason) => (Vec::new(), Some(reason)),
    };
    let changes = edits
        .iter()
        .filter_map(|edit| match edit {
            Edit::SetAttribute { node, name, value } => Some(PropertyChange {
                node: *node,
                label: label(session, *node),
                property: name.clone(),
                value: value.clone(),
            }),
            _ => None,
        })
        .collect();
    ActionAvailability {
        id: action,
        label: action.label(),
        reason,
        changes,
        edits,
    }
}

fn label(session: &DesignerSession, id: NodeId) -> String {
    crate::flow_layout_review::geometry::label(session.document(), id)
}
