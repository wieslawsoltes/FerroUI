//! DockPanel properties and the active edge for one direct authored child.
use super::FlowLayoutGroup as Group;
use super::field::{Field, options};
use super::fields::Fields;
use crate::layout_property::LayoutTarget;
use ferroui_controls::{Control, DockPanel};

pub(super) fn fields<'a, 'b>(
    panel: &'a LayoutTarget<'b>,
    dock: &DockPanel,
    child: Option<&'a LayoutTarget<'b>>,
) -> Fields<'a, 'b> {
    let fill = dock.last_child_fill();
    let mut items = vec![
        Field::choice(
            panel,
            DockPanel::last_child_fill_property().as_property(),
            "Fill last child",
            Group::Flow,
            fill,
            options::TOGGLE,
        )
        .with_toggle(fill),
        Field::number(
            panel,
            DockPanel::horizontal_spacing_property().as_property(),
            "Horizontal spacing",
            Group::Flow,
            dock.horizontal_spacing(),
        ),
        Field::number(
            panel,
            DockPanel::vertical_spacing_property().as_property(),
            "Vertical spacing",
            Group::Flow,
            dock.vertical_spacing(),
        ),
    ];
    if let Some((target, child)) = child.and_then(|target| {
        target
            .layout
            .downcast_ref::<Control>()
            .map(|child| (target, child))
    }) {
        let mut edge = Field::choice(
            target,
            DockPanel::dock_property().as_property(),
            "Dock edge",
            Group::Child,
            DockPanel::get_dock(child),
            options::DOCK_EDGE,
        )
        .attached("DockPanel.Dock");
        if fill
            && dock
                .children()
                .snapshot()
                .last()
                .is_some_and(|last| *last == child.to_ref())
        {
            edge = edge.unavailable(
                "The last child fills the remaining space. Turn off Fill last child to choose an edge.",
            );
        }
        items.push(edge);
    }
    Fields { axis: None, items }
}
