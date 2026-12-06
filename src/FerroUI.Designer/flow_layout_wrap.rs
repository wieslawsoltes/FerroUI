//! WrapPanel properties with groups following the active main and cross axes.
use super::field::{Field, options};
use super::fields::Fields;
use super::{FlowAxis, FlowLayoutGroup as Group};
use crate::layout_property::LayoutTarget;
use ferroui_controls::WrapPanel;

pub(super) fn fields<'a, 'b>(panel: &'a LayoutTarget<'b>, wrap: &WrapPanel) -> Fields<'a, 'b> {
    let orientation = wrap.orientation();
    let axis = FlowAxis::from(orientation);
    let (width_group, height_group) = match axis {
        FlowAxis::Horizontal => (Group::Main, Group::Cross),
        FlowAxis::Vertical => (Group::Cross, Group::Main),
    };
    let width = wrap.item_width();
    let height = wrap.item_height();
    Fields {
        axis: Some(axis),
        items: vec![
            Field::choice(
                panel,
                WrapPanel::orientation_property().as_property(),
                "Orientation",
                Group::Flow,
                orientation,
                options::ORIENTATION,
            ),
            Field::choice(
                panel,
                WrapPanel::items_alignment_property().as_property(),
                "Align items",
                Group::Main,
                wrap.items_alignment(),
                options::WRAP_ALIGNMENT,
            ),
            Field::choice(
                panel,
                WrapPanel::items_stretch_property().as_property(),
                "Stretch final item",
                Group::Main,
                wrap.items_stretch(),
                options::WRAP_STRETCH,
            ),
            Field::number(
                panel,
                WrapPanel::item_spacing_property().as_property(),
                "Item spacing",
                Group::Main,
                wrap.item_spacing(),
            ),
            Field::number(
                panel,
                WrapPanel::line_spacing_property().as_property(),
                "Line spacing",
                Group::Cross,
                wrap.line_spacing(),
            ),
            Field::number(
                panel,
                WrapPanel::item_width_property().as_property(),
                "Item width",
                width_group,
                width,
            )
            .automatic_dimension(width.is_nan()),
            Field::number(
                panel,
                WrapPanel::item_height_property().as_property(),
                "Item height",
                height_group,
                height,
            )
            .automatic_dimension(height.is_nan()),
        ],
    }
}
