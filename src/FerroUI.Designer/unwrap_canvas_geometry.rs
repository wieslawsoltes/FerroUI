//! Verify and solve the native Canvas geometry of an unwrapped group.

use crate::affine_manipulation;
use crate::arrangement::slot_for_exact_translation;
use crate::runtime::RuntimePreview;
use crate::{layout_candidate, DesignerSession};
use ferroui_base::data::{BindingOperations, BindingPriority};
use ferroui_base::diagnostics::FerroObjectDiagnosticExtensions;
use ferroui_base::layout::{LayoutHelper, Layoutable};
use ferroui_base::{Matrix, ObjectType, Point, Rect, Ref, Size, Visual};
use ferroui_controls::{Canvas, Control, Decorator, Panel};
use ferroui_designer_core::{Document, NodeId, NodeKind};
use ferroui_designer_tools::{Point as LayoutPoint, SelectionUnwrap};
use std::collections::BTreeSet;

pub(crate) struct CanvasAnchors {
    pub(crate) node: NodeId,
    pub(crate) left: Option<f64>,
    pub(crate) top: Option<f64>,
}

pub(crate) fn plan(
    session: &DesignerSession,
    layout: &SelectionUnwrap,
    adopted: &Document,
) -> Result<Vec<CanvasAnchors>, String> {
    let accepted = Accepted::capture(session, layout)?;
    let mut anchors = Vec::new();
    layout_candidate::compare_checked(session, adopted, &[], false, |candidate| {
        let canvas = accepted.candidate_canvas(candidate, layout)?;
        let local = affine_manipulation::inverse(canvas.transform)
            .ok_or("The destination Canvas has no invertible affine artboard transform")?;
        let local = Matrix {
            m31: 0.0,
            m32: 0.0,
            ..local
        };
        anchors = accepted
            .children
            .iter()
            .filter_map(|&(id, before)| solve(candidate, id, before, local).transpose())
            .collect::<Result<_, _>>()?;
        Ok(())
    })?;
    Ok(anchors)
}

pub(crate) fn verify(
    session: &DesignerSession,
    layout: &SelectionUnwrap,
    candidate: &RuntimePreview,
) -> Result<(), String> {
    let accepted = Accepted::capture(session, layout)?;
    accepted.candidate_canvas(candidate, layout)?;
    for (node, before) in accepted.children {
        let child = mapped_visual(candidate, node)?;
        if !before.matches(Pose::read(candidate, &child)?) {
            return Err(
                "The proposed Canvas anchors do not preserve every child’s native bounds".into(),
            );
        }
    }
    Ok(())
}

fn solve(
    candidate: &RuntimePreview,
    node: NodeId,
    before: Pose,
    to_canvas: Matrix,
) -> Result<Option<CanvasAnchors>, String> {
    let child = mapped_visual(candidate, node)?;
    let after = Pose::read(candidate, &child)?;
    if !before.same_shape(after) {
        return Err(
            "The Canvas changes a child’s measured size or transform. Use Adopt Parent Layout to review that change."
                .into(),
        );
    }
    if before.matches(after) {
        return Ok(None);
    }
    let layout = child
        .cast::<Layoutable>()
        .ok_or("The promoted child has no native arrange slot")?;
    let delta = (before.origin() - after.origin()).transform(to_canvas);
    let dx = if close(delta.x, 0.0) { 0.0 } else { delta.x };
    let dy = if close(delta.y, 0.0) { 0.0 } else { delta.y };
    if !dx.is_finite() || !dy.is_finite() || (dx == 0.0 && dy == 0.0) {
        return Err("The Canvas transform cannot represent this measured move".into());
    }
    guard_anchors(&layout, dx != 0.0, dy != 0.0)?;
    let slot = slot_for_exact_translation(&layout, LayoutPoint::new(dx, dy))?;
    if !slot.x.is_finite() || !slot.y.is_finite() {
        return Err("The required Canvas anchors are not finite".into());
    }
    Ok(Some(CanvasAnchors {
        node,
        left: (dx != 0.0).then_some(slot.x),
        top: (dy != 0.0).then_some(slot.y),
    }))
}

fn guard_anchors(layout: &Layoutable, x: bool, y: bool) -> Result<(), String> {
    for (active, properties) in [
        (x, [Canvas::left_property(), Canvas::right_property()]),
        (y, [Canvas::top_property(), Canvas::bottom_property()]),
    ] {
        if !active {
            continue;
        }
        for property in properties {
            let property = property.as_property();
            let diagnostic = layout.get_diagnostic(property);
            if layout.has_local_value_binding(property)
                || BindingOperations::get_binding_expression_base(layout, property).is_some()
                || diagnostic.priority() == BindingPriority::Animation
                || diagnostic.is_overridden_current_value()
            {
                return Err(format!(
                    "Canvas.{} is controlled by a binding, animation, or runtime override",
                    property.name()
                ));
            }
        }
    }
    Ok(())
}

struct Accepted {
    canvas: Pose,
    promoted: Vec<NodeId>,
    children: Vec<(NodeId, Pose)>,
}

impl Accepted {
    fn capture(session: &DesignerSession, layout: &SelectionUnwrap) -> Result<Self, String> {
        let document = session.document();
        let ast = document.ast();
        if ast
            .node(layout.parent)
            .is_none_or(|node| node.local_name() != "Canvas")
        {
            return Err("Keeping positions requires an authored Canvas parent".into());
        }
        let preview = &session.preview;
        let canvas = native_canvas(preview, layout.parent)?;
        let visual = canvas.clone().upcast::<Visual>();
        let mut members = native_ids(preview, &visual, &canvas.children().snapshot())?;
        let authored = ast
            .element_children(layout.container)
            .into_iter()
            .filter(|&id| {
                ast.node(id)
                    .is_some_and(|node| node.kind == NodeKind::Element)
            });
        if !members.iter().copied().eq(authored) {
            return Err("Keeping positions needs a complete authored Canvas child list".into());
        }
        let index = members
            .iter()
            .position(|&id| id == layout.wrapper)
            .ok_or("The wrapper is no longer a direct native Canvas child")?;
        let wrapper = mapped_visual(preview, layout.wrapper)?;
        let children = if let Some(panel) = wrapper
            .cast::<Panel>()
            .filter(|panel| !panel.is_items_host())
        {
            native_ids(preview, &wrapper, &panel.children().snapshot())?
        } else if let Some(decorator) = wrapper.cast::<Decorator>() {
            native_ids(preview, &wrapper, decorator.child().as_slice())?
        } else {
            return Err("The wrapper has no direct authored native child list".into());
        };
        if children != layout.children {
            return Err("Keeping positions needs the wrapper’s complete direct child list".into());
        }
        let children = children
            .into_iter()
            .map(|id| {
                let visual = mapped_visual(preview, id)?;
                let pose = Pose::read(preview, &visual)?;
                if pose.size.width <= 0.0 || pose.size.height <= 0.0 {
                    return Err("Every promoted control must have visible measured bounds".into());
                }
                Ok((id, pose))
            })
            .collect::<Result<_, String>>()?;
        members.splice(index..=index, layout.children.iter().copied());
        Ok(Self {
            canvas: Pose::read(preview, &visual)?,
            promoted: members,
            children,
        })
    }

    fn candidate_canvas(
        &self,
        candidate: &RuntimePreview,
        layout: &SelectionUnwrap,
    ) -> Result<Pose, String> {
        let canvas = native_canvas(candidate, layout.parent)?;
        let visual = canvas.clone().upcast::<Visual>();
        let pose = Pose::read(candidate, &visual)?;
        if !self.canvas.matches(pose)
            || native_ids(candidate, &visual, &canvas.children().snapshot())? != self.promoted
        {
            return Err(
                "The proposed Canvas does not retain its native geometry and child order".into(),
            );
        }
        Ok(pose)
    }
}

fn native_canvas(preview: &RuntimePreview, id: NodeId) -> Result<Ref<Canvas>, String> {
    let visual = preview
        .unique_scenario_visual(id)
        .map_err(|_| "Keeping positions requires one native instance of the authored Canvas")?
        .ok_or("Keeping positions requires a measured authored Canvas")?;
    if !visual
        .get_type()
        .identity()
        .is_some_and(|identity| std::ptr::eq(identity, Canvas::IDENTITY))
    {
        return Err("Keeping positions requires the built-in native Canvas".into());
    }
    visual
        .cast::<Canvas>()
        .filter(|canvas| !canvas.is_items_host())
        .ok_or_else(|| "Keeping positions requires the built-in native Canvas".into())
}

fn mapped_visual(preview: &RuntimePreview, id: NodeId) -> Result<Ref<Visual>, String> {
    preview.visual(id).ok_or_else(|| {
        "Keeping positions requires an authored native layout for every control".into()
    })
}

fn native_ids(
    preview: &RuntimePreview,
    owner: &Ref<Visual>,
    children: &[Ref<Control>],
) -> Result<Vec<NodeId>, String> {
    let mut seen = BTreeSet::new();
    children
        .iter()
        .map(|child| {
            preview
                .source_id(child)
                .filter(|id| seen.insert(*id))
                .filter(|&id| preview.visual(id).is_some_and(|mapped| mapped == *child))
                .filter(|_| child.visual_parent().is_some_and(|parent| parent == *owner))
                .ok_or_else(|| "The layout contains generated or ambiguous native children".into())
        })
        .collect()
}

#[derive(Clone, Copy)]
struct Pose {
    size: Size,
    transform: Matrix,
    artboard_bounds: Rect,
}

impl Pose {
    fn read(preview: &RuntimePreview, visual: &Ref<Visual>) -> Result<Self, String> {
        let native = visual
            .cast::<Layoutable>()
            .filter(|layout| {
                layout.is_effectively_visible()
                    && layout.is_arrange_valid()
                    && layout.is_measure_valid()
            })
            .ok_or("Wait for a visible, settled native layout for every promoted control")?;
        let artboard = preview.host.clone().upcast::<Visual>();
        let transform = visual
            .transform_to_visual(&artboard)
            .and_then(affine_manipulation::affine)
            .filter(|matrix| affine_manipulation::inverse(*matrix).is_some())
            .ok_or("Keeping positions requires an invertible affine artboard transform")?;
        let size = native.bounds().size();
        let artboard_bounds = Rect::from_size(size).transform_to_aabb(transform);
        if ![
            size.width,
            size.height,
            transform.m11,
            transform.m12,
            transform.m21,
            transform.m22,
            transform.m31,
            transform.m32,
            artboard_bounds.x,
            artboard_bounds.y,
            artboard_bounds.width,
            artboard_bounds.height,
        ]
        .into_iter()
        .all(f64::is_finite)
        {
            return Err("Keeping positions requires finite native layout bounds".into());
        }
        Ok(Self {
            size,
            transform,
            artboard_bounds,
        })
    }

    fn origin(self) -> Point {
        Point::new(self.transform.m31, self.transform.m32)
    }

    fn same_shape(self, other: Self) -> bool {
        close(self.size.width, other.size.width)
            && close(self.size.height, other.size.height)
            && close(self.artboard_bounds.width, other.artboard_bounds.width)
            && close(self.artboard_bounds.height, other.artboard_bounds.height)
            && close(self.transform.m11, other.transform.m11)
            && close(self.transform.m12, other.transform.m12)
            && close(self.transform.m21, other.transform.m21)
            && close(self.transform.m22, other.transform.m22)
    }

    fn matches(self, other: Self) -> bool {
        self.same_shape(other)
            && close(self.transform.m31, other.transform.m31)
            && close(self.transform.m32, other.transform.m32)
            && close(self.artboard_bounds.x, other.artboard_bounds.x)
            && close(self.artboard_bounds.y, other.artboard_bounds.y)
    }
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= LayoutHelper::LAYOUT_EPSILON
}
