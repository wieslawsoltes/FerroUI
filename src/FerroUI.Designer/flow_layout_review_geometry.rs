//! Stable authored membership of a measured native Flow panel.

use crate::runtime::RuntimePreview;
use ferroui_base::{ObjectType, Ref, Visual};
use ferroui_controls::{FlexPanel, Panel, ReversibleStackPanel, StackPanel, WrapPanel};
use ferroui_designer_core::{Document, NodeId, NodeKind};

pub(super) struct NativeLayout {
    pub(super) key: &'static str,
    pub(super) value: String,
    pub(super) members: Vec<NodeId>,
    pub(super) visible: Vec<NodeId>,
}

pub(super) fn native_layout(
    preview: &RuntimePreview,
    document: &Document,
    owner: NodeId,
) -> Result<NativeLayout, String> {
    let panel = preview
        .unique_scenario_visual(owner)
        .map_err(|_| "Direction review needs a single authored native Flow panel")?
        .filter(|visual| visual.is_effectively_visible())
        .and_then(|visual| visual.cast::<Panel>())
        .filter(|panel| !panel.is_items_host())
        .ok_or("Direction review needs a visible authored native Flow panel")?;
    let source = document.ast().node(owner).ok_or("The Flow panel changed")?;
    let (key, value) =
        match source.local_name() {
            "StackPanel" => exact::<StackPanel>(&panel)
                .map(|p| ("Orientation", format!("{:?}", p.orientation()))),
            "ReversibleStackPanel" => exact::<ReversibleStackPanel>(&panel)
                .map(|p| ("Orientation", format!("{:?}", p.orientation()))),
            "WrapPanel" => exact::<WrapPanel>(&panel)
                .map(|p| ("Orientation", format!("{:?}", p.orientation()))),
            "FlexPanel" => {
                exact::<FlexPanel>(&panel).map(|p| ("Direction", format!("{:?}", p.direction())))
            }
            _ => None,
        }
        .ok_or("Direction review supports native Stack, Reversible Stack, Wrap, and Flex panels")?;
    let ast = document.ast();
    let authored: Vec<_> = source
        .children
        .iter()
        .filter_map(|&node| ast.node(node))
        .flat_map(|node| match node.kind {
            NodeKind::Element => std::slice::from_ref(&node.id),
            NodeKind::PropertyElement if node.local_name().ends_with(".Children") => &node.children,
            _ => &[],
        })
        .copied()
        .filter(|&node| {
            ast.node(node)
                .is_some_and(|node| node.kind == NodeKind::Element)
        })
        .collect();
    let native: Ref<Visual> = panel.clone().upcast();
    let children = panel.children().snapshot();
    let mut members = Vec::with_capacity(children.len());
    let mut visible = Vec::with_capacity(children.len());
    for child in children.iter() {
        let id = preview
            .source_id(child)
            .filter(|&id| preview.visual(id).is_some_and(|visual| visual == *child))
            .filter(|_| child.visual_parent().is_some_and(|parent| parent == native))
            .ok_or(
                "Direction review needs direct authored children with one native instance each",
            )?;
        members.push(id);
        if child.is_effectively_visible() {
            visible.push(id);
        }
    }
    if members != authored {
        return Err(
            "Direction review needs a complete authored child list in native source order".into(),
        );
    }
    Ok(NativeLayout {
        key,
        value,
        members,
        visible,
    })
}

fn exact<T: ObjectType>(panel: &Panel) -> Option<&T> {
    let identity = panel.get_type().identity()?;
    if std::ptr::eq(identity, T::IDENTITY) {
        panel.downcast_ref::<T>()
    } else {
        None
    }
}

pub(super) fn label(document: &Document, id: NodeId) -> String {
    document
        .ast()
        .node(id)
        .map(|node| node.xaml_name().unwrap_or(node.local_name()))
        .unwrap_or_default()
        .into()
}
