//! Shared drop planning for Studio, embedded designers and automation.
use crate::placement_landing::PlacementContents;
use crate::{DesignerSession, LayoutEditPreview, OutlinePlacement, PlacementLanding};
use ferroui_base::Point;
use ferroui_designer_core::{Edit, NodeId};
use ferroui_designer_tools::Rect;

pub enum PlacementOrigin<'a> {
    Asset(&'a str),
    Node {
        node: NodeId,
        grab: Option<Point>,
    },
    Nodes {
        nodes: &'a [NodeId],
        anchor: NodeId,
        grab: Option<Point>,
    },
}

pub enum PlacementTarget {
    Outline {
        node: NodeId,
        position: OutlinePlacement,
    },
    Canvas(Point),
}

pub struct PlacementPlan {
    pub edits: Vec<Edit>,
    pub bounds: Option<Rect>,
    pub description: String,
    pub landing: Option<PlacementLanding>,
}

impl DesignerSession {
    pub fn plan_resize_handle(
        &self,
        node: NodeId,
        handle: u8,
        dx: f64,
        dy: f64,
    ) -> Result<Vec<Edit>, String> {
        self.validate_resize_handle(handle, dx, dy)?;
        let host = self.preview.host.clone().upcast();
        let before = self
            .preview
            .bounds(node, &host)
            .ok_or("The selected control has no measured bounds")?;
        let after = crate::affine_manipulation::resize(before, dx, dy, handle);
        crate::workspace_tools::resize_edits(self, node, before, after).map(|(edits, _)| edits)
    }

    pub(crate) fn validate_resize_handle(
        &self,
        handle: u8,
        dx: f64,
        dy: f64,
    ) -> Result<(), String> {
        if handle > 7
            || ![dx, dy]
                .iter()
                .all(|value| value.is_finite() && value.abs() <= 6144.0)
            || !self.can_manipulate()
        {
            return Err(
                "Resize a current preview control with a valid handle and displacement".into(),
            );
        }
        Ok(())
    }

    /// Resolve a gesture against the current native layout and return a source transaction.
    pub fn plan_placement(
        &self,
        origin: PlacementOrigin<'_>,
        target: PlacementTarget,
    ) -> Result<PlacementPlan, String> {
        match target {
            PlacementTarget::Outline { node, position } => {
                let (edits, description, moving) = match origin {
                    PlacementOrigin::Asset(source) => (
                        self.plan_outline_insert(source, node, position)?,
                        "Insert control",
                        None,
                    ),
                    PlacementOrigin::Node { node: moving, .. } => (
                        self.plan_outline_move(moving, node, position)?,
                        "Move control",
                        Some(vec![moving]),
                    ),
                    PlacementOrigin::Nodes { nodes, .. } => (
                        self.plan_outline_move_many(nodes, node, position)?,
                        "Move selected controls",
                        Some(
                            ferroui_designer_tools::outermost(self.document(), nodes)
                                .map_err(|error| error.to_string())?,
                        ),
                    ),
                };
                let (owner, container) = self.outline_drop_slot(node, position)?;
                let landing = self.draft_landing(owner, container, &edits, moving.as_deref())?;
                Ok(PlacementPlan {
                    edits,
                    bounds: None,
                    description: description.into(),
                    landing,
                })
            }
            PlacementTarget::Canvas(point) => match origin {
                PlacementOrigin::Asset(source) => {
                    self.measured_placement(&self.preview_layout_insert_nearby(source, point)?)
                }
                PlacementOrigin::Node { node, grab } => {
                    let artboard = self.preview.host.clone().upcast();
                    let bounds = self
                        .preview
                        .bounds(node, &artboard)
                        .ok_or("The control has no measured bounds")?;
                    let grab = grab.unwrap_or_else(|| Point::new(bounds.x, bounds.y));
                    let delta = Point::new(point.x - grab.x, point.y - grab.y);
                    if let Some(preview) = self.preview_layout_move(&[node], point, delta)? {
                        return self.measured_placement(&preview);
                    }
                    let edits = self.plan_artboard_translation(node, point, delta)?;
                    let landing = self.translation_landing(node, &edits, &[node])?;
                    let bounds = Rect::new(
                        bounds.x + delta.x,
                        bounds.y + delta.y,
                        bounds.width,
                        bounds.height,
                    );
                    Ok(PlacementPlan {
                        edits,
                        bounds: Some(bounds),
                        description: "Move control".into(),
                        landing,
                    })
                }
                PlacementOrigin::Nodes {
                    nodes,
                    anchor,
                    grab,
                } => {
                    if !nodes.contains(&anchor) {
                        return Err("Start the drag on a selected control".into());
                    }
                    let artboard = self.preview.host.clone().upcast();
                    let bounds = self
                        .preview
                        .bounds(anchor, &artboard)
                        .ok_or("The dragged selection has no measured bounds")?;
                    let grab = grab.unwrap_or_else(|| Point::new(bounds.x, bounds.y));
                    let delta = Point::new(point.x - grab.x, point.y - grab.y);
                    if let Some(preview) = self.preview_layout_move(nodes, point, delta)? {
                        return self.measured_placement(&preview);
                    }
                    let target = crate::workspace_layout_helpers::layout_target(self, point, nodes)
                        .filter(|target| self.is_free_canvas(*target))
                        .ok_or("Drop the selection into a supported layout container")?;
                    if !nodes.iter().all(|node| {
                        crate::workspace_tools::parent(self, *node).ok() == Some(target)
                    }) {
                        return Err("Choose a Canvas that owns the full selection".into());
                    }
                    let edits = self.plan_selection_translation(
                        nodes,
                        ferroui_designer_tools::Point::new(delta.x, delta.y),
                    )?;
                    let bounds = self.canvas_selection_bounds(nodes, false)?;
                    let landing = self.translation_landing(anchor, &edits, nodes)?;
                    Ok(PlacementPlan {
                        edits,
                        bounds: Some(Rect::new(
                            bounds.x + delta.x,
                            bounds.y + delta.y,
                            bounds.width,
                            bounds.height,
                        )),
                        description: "Move selected controls".into(),
                        landing,
                    })
                }
            },
        }
    }

    fn measured_placement(&self, preview: &LayoutEditPreview) -> Result<PlacementPlan, String> {
        let edits = preview.source_edits(self)?;
        let helpers = &preview.helpers;
        let bounds = helpers
            .scene
            .placement
            .as_ref()
            .map(|placement| helpers.to_artboard.bounds(placement.bounds))
            .transpose()
            .map_err(|error| error.to_string())?;
        Ok(PlacementPlan {
            edits,
            bounds,
            description: preview.description().into(),
            landing: preview
                .contents
                .clone()
                .and_then(|contents| contents.measure(self, preview.target())),
        })
    }

    fn translation_landing(
        &self,
        anchor: NodeId,
        edits: &[Edit],
        nodes: &[NodeId],
    ) -> Result<Option<PlacementLanding>, String> {
        let owner = crate::workspace_tools::parent(self, anchor)?;
        let container = self
            .document()
            .ast()
            .node(anchor)
            .and_then(|node| node.parent)
            .ok_or("The dragged control has no source parent")?;
        self.draft_landing(owner, container, edits, Some(nodes))
    }

    fn draft_landing(
        &self,
        owner: NodeId,
        container: NodeId,
        edits: &[Edit],
        moving: Option<&[NodeId]>,
    ) -> Result<Option<PlacementLanding>, String> {
        let mut candidate = self.document().snapshot_without_history();
        let change = candidate
            .apply("Validate drop landing", edits.to_vec())
            .map_err(|error| error.to_string())?;
        let contents = PlacementContents::from_draft(
            &candidate,
            container,
            moving.unwrap_or(&change.inserted),
            moving.is_none(),
        );
        Ok(contents.and_then(|contents| contents.measure(self, owner)))
    }
}
