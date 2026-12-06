//! Landing context comes from the accepted draft, while bounds come from the live artboard.
use crate::DesignerSession;
use ferroui_designer_core::{Document, Node, NodeId, NodeKind};
use ferroui_designer_tools::Rect;
use serde::Serialize;
use std::collections::BTreeSet;

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlacementLanding {
    pub owner: NodeId,
    pub container: NodeId,
    /// Final zero-based content index. A noncontiguous selection has no single index.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub index: Option<usize>,
    pub path: Vec<PlacementLandingNode>,
    pub items: Vec<PlacementLandingNode>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub before: Option<PlacementLandingNode>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub after: Option<PlacementLandingNode>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub owner_bounds: Option<Rect>,
}

#[derive(Clone, Debug, Serialize)]
pub struct PlacementLandingNode {
    /// A previewed insertion has no accepted authored identity yet.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub node: Option<NodeId>,
    #[serde(rename = "type")]
    pub control_type: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub bounds: Option<Rect>,
}

impl PlacementLandingNode {
    fn new(node: &Node, existing: bool) -> Self {
        Self {
            node: existing.then_some(node.id),
            control_type: node.local_name().to_owned(),
            name: node.xaml_name().map(str::to_owned),
            bounds: None,
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct PlacementContents {
    container: NodeId,
    index: Option<usize>,
    items: Vec<PlacementLandingNode>,
    before: Option<NodeId>,
    after: Option<NodeId>,
}

impl PlacementContents {
    /// Read the actual destination order after the checked edits have been applied to a draft.
    pub(crate) fn from_draft(
        draft: &Document,
        container: NodeId,
        nodes: &[NodeId],
        inserting: bool,
    ) -> Option<Self> {
        let ast = draft.ast();
        let children: Vec<_> = ast
            .element_children(container)
            .into_iter()
            .filter_map(|id| ast.node(id).filter(|node| node.kind == NodeKind::Element))
            .collect();
        let selected: BTreeSet<_> = nodes.iter().copied().collect();
        let mut positions = children
            .iter()
            .enumerate()
            .filter_map(|(index, node)| selected.contains(&node.id).then_some(index));
        let first = positions.next()?;
        let mut last = first;
        let mut items = vec![PlacementLandingNode::new(children[first], !inserting)];
        for index in positions {
            last = index;
            items.push(PlacementLandingNode::new(children[index], !inserting));
        }
        // Inserted descendants are part of the snippet, rather than distinct content items.
        // A move can claim a destination only if the entire top-level selection is in it.
        if !inserting && items.len() != selected.len() {
            return None;
        }
        let contiguous = last - first + 1 == items.len();
        Some(Self {
            container,
            index: contiguous.then_some(first),
            items,
            before: first
                .checked_sub(1)
                .filter(|_| contiguous)
                .map(|index| children[index].id),
            after: children
                .get(last + 1)
                .filter(|_| contiguous)
                .map(|node| node.id),
        })
    }

    pub(crate) fn measure(
        self,
        session: &DesignerSession,
        owner: NodeId,
    ) -> Option<PlacementLanding> {
        let ast = session.document().ast();
        let mut path = Vec::new();
        let mut ancestor = Some(owner);
        while let Some(id) = ancestor {
            let node = ast.node(id)?;
            if node.kind == NodeKind::Element {
                path.push(PlacementLandingNode::new(node, true));
            }
            ancestor = node.parent;
        }
        path.reverse();
        let artboard = session.preview_host().upcast();
        let bounds = |id| {
            let native = session.preview.bounds(id, &artboard)?;
            let rect = Rect::new(native.x, native.y, native.width, native.height);
            rect.validate().ok()?;
            Some(rect)
        };
        let neighbor = |id| {
            let mut item = PlacementLandingNode::new(ast.node(id)?, true);
            item.bounds = bounds(id);
            Some(item)
        };
        Some(PlacementLanding {
            owner,
            container: self.container,
            index: self.index,
            path,
            items: self.items,
            before: self.before.and_then(neighbor),
            after: self.after.and_then(neighbor),
            owner_bounds: bounds(owner),
        })
    }
}
