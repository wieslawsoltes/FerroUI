use crate::{DesignerSession, NodeId};
use ferroui_base::input::KeyModifiers;
use ferroui_base::{Point, Rect, Ref, Visual};
use serde::Deserialize;
use std::collections::BTreeSet;

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum MarqueeMode {
    Replace,
    Add,
    Toggle,
    Subtract,
}

impl From<KeyModifiers> for MarqueeMode {
    fn from(modifiers: KeyModifiers) -> Self {
        match (
            modifiers.contains(KeyModifiers::CONTROL),
            modifiers.contains(KeyModifiers::SHIFT),
        ) {
            (false, false) => Self::Replace,
            (false, true) => Self::Add,
            (true, false) => Self::Toggle,
            (true, true) => Self::Subtract,
        }
    }
}

pub(crate) fn marquee_rect(start: Point, end: Point) -> Rect {
    Rect::new(
        start.x.min(end.x),
        start.y.min(end.y),
        (start.x - end.x).abs(),
        (start.y - end.y).abs(),
    )
}

pub(crate) fn marquee_selection(
    session: &DesignerSession,
    relative_to: &Ref<Visual>,
    start: Point,
    end: Point,
    initial: &[NodeId],
    mode: MarqueeMode,
) -> Vec<NodeId> {
    let rect = marquee_rect(start, end);
    let crossing = end.x < start.x;
    let ast = session.document().ast();
    let hits = ast
        .elements()
        .filter(|node| node.id != ast.root() && session.can_canvas_select(node.id))
        .filter_map(|node| {
            if !session.preview.visual(node.id)?.is_effectively_visible() {
                return None;
            }
            let bounds = session.preview.bounds(node.id, relative_to)?;
            if !(bounds.width > 0.0 && bounds.height > 0.0) {
                return None;
            }
            let hit = if crossing {
                rect.intersects(bounds)
            } else {
                rect.contains_rect(bounds)
            };
            hit.then_some(node.id)
        })
        .collect::<Vec<_>>();
    if matches!(mode, MarqueeMode::Replace) {
        return hits;
    }

    let hit_set: BTreeSet<_> = hits.iter().copied().collect();
    let mut result = initial
        .iter()
        .copied()
        .filter(|id| matches!(mode, MarqueeMode::Add) || !hit_set.contains(id))
        .collect::<Vec<_>>();
    if !matches!(mode, MarqueeMode::Subtract) {
        let initial_set: BTreeSet<_> = initial.iter().copied().collect();
        result.extend(hits.into_iter().filter(|id| !initial_set.contains(id)));
    }
    result
}
