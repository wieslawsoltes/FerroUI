//! Available properties for the measured flow context.
use super::field::{Field, options};
use super::{Context, FlowAxis, FlowLayoutGroup as Group};
use crate::layout_property::LayoutTarget;
use ferroui_base::layout::Layoutable;
use ferroui_controls::{
    DockPanel, Flex, FlexDirection, FlexPanel, ReversibleStackPanel, StackPanel, WrapPanel,
};

pub(super) struct Fields<'a, 'b> {
    pub(super) axis: Option<FlowAxis>,
    pub(super) items: Vec<Field<'a, 'b>>,
}

impl<'a, 'b> Fields<'a, 'b> {
    pub(super) fn of(context: &'a Context<'b>) -> Self {
        let panel = &context.panel;
        if let Some(dock) = panel.layout.downcast_ref::<DockPanel>() {
            return super::dock::fields(panel, dock, context.child.as_ref());
        }
        if let Some(wrap) = panel.layout.downcast_ref::<WrapPanel>() {
            return super::wrap::fields(panel, wrap);
        }
        if let Some(flex) = panel.layout.downcast_ref::<FlexPanel>() {
            let axis = match flex.direction() {
                FlexDirection::Row | FlexDirection::RowReverse => FlowAxis::Horizontal,
                FlexDirection::Column | FlexDirection::ColumnReverse => FlowAxis::Vertical,
            };
            let mut fields = Self {
                axis: Some(axis),
                items: Vec::new(),
            };
            fields.flex(panel, flex, context.child.as_ref(), axis);
            return fields;
        }
        let stack = panel
            .layout
            .downcast_ref::<StackPanel>()
            .expect("flow context has a native Flow panel");
        let axis = FlowAxis::from(stack.orientation());
        let mut fields = Self {
            axis: Some(axis),
            items: Vec::new(),
        };
        fields.stack(panel, stack, context.child.as_ref(), axis);
        fields
    }

    fn stack(
        &mut self,
        panel: &'a LayoutTarget<'b>,
        stack: &StackPanel,
        child: Option<&'a LayoutTarget<'b>>,
        axis: FlowAxis,
    ) {
        use options::*;
        self.items.push(Field::choice(
            panel,
            StackPanel::orientation_property().as_property(),
            "Orientation",
            Group::Flow,
            stack.orientation(),
            ORIENTATION,
        ));
        if let Some(reversible) = panel.layout.downcast_ref::<ReversibleStackPanel>() {
            let reversed = reversible.reverse_order();
            self.items.push(
                Field::choice(
                    panel,
                    ReversibleStackPanel::reverse_order_property().as_property(),
                    "Reverse order",
                    Group::Flow,
                    reversed,
                    TOGGLE,
                )
                .with_toggle(reversed),
            );
        }
        self.items.push(
            Field::number(
                panel,
                StackPanel::spacing_property().as_property(),
                "Spacing",
                Group::Main,
                stack.spacing(),
            )
            .signed(),
        );
        if let Some(child) = child {
            let mut alignment = match axis {
                FlowAxis::Horizontal => Field::choice(
                    child,
                    Layoutable::vertical_alignment_property().as_property(),
                    "Cross-axis alignment",
                    Group::Child,
                    child.layout.vertical_alignment(),
                    VERTICAL,
                ),
                FlowAxis::Vertical => Field::choice(
                    child,
                    Layoutable::horizontal_alignment_property().as_property(),
                    "Cross-axis alignment",
                    Group::Child,
                    child.layout.horizontal_alignment(),
                    HORIZONTAL,
                ),
            };
            if panel
                .rust
                .is_some_and(|(_, mapped)| mapped.expressions.contains_key("Orientation"))
            {
                alignment = alignment.unavailable(
                    "The StackPanel direction is a Rust expression; choose the alignment in source",
                );
            }
            self.items.push(alignment);
        }
    }

    fn flex(
        &mut self,
        panel: &'a LayoutTarget<'b>,
        flex: &FlexPanel,
        child: Option<&'a LayoutTarget<'b>>,
        axis: FlowAxis,
    ) {
        use options::*;
        self.items.extend([
            Field::choice(
                panel,
                FlexPanel::direction_property().as_property(),
                "Direction",
                Group::Flow,
                flex.direction(),
                DIRECTION,
            ),
            Field::choice(
                panel,
                FlexPanel::wrap_property().as_property(),
                "Wrap",
                Group::Flow,
                flex.wrap(),
                WRAP,
            ),
            Field::choice(
                panel,
                FlexPanel::justify_content_property().as_property(),
                "Justify items",
                Group::Main,
                flex.justify_content(),
                JUSTIFY,
            ),
            Field::choice(
                panel,
                FlexPanel::align_items_property().as_property(),
                "Align items",
                Group::Cross,
                flex.align_items(),
                ALIGN_ITEMS,
            ),
            Field::choice(
                panel,
                FlexPanel::align_content_property().as_property(),
                "Align lines",
                Group::Cross,
                flex.align_content(),
                ALIGN_CONTENT,
            ),
        ]);
        let (row_group, column_group) = match axis {
            FlowAxis::Horizontal => (Group::Cross, Group::Main),
            FlowAxis::Vertical => (Group::Main, Group::Cross),
        };
        self.items.extend([
            Field::number(
                panel,
                FlexPanel::row_spacing_property().as_property(),
                "Row spacing",
                row_group,
                flex.row_spacing(),
            ),
            Field::number(
                panel,
                FlexPanel::column_spacing_property().as_property(),
                "Column spacing",
                column_group,
                flex.column_spacing(),
            ),
        ]);
        if let Some(child) = child {
            let alignment = Flex::get_align_self(&child.layout);
            let align = Field::choice(
                child,
                Flex::align_self_property().as_property(),
                "Item alignment",
                Group::Child,
                alignment,
                ALIGN_SELF,
            )
            .attached("Flex.AlignSelf")
            .with_value(alignment.map_or_else(|| "Auto".into(), |value| format!("{value:?}")));
            self.items.extend([
                align,
                Field::number(
                    child,
                    Flex::grow_property().as_property(),
                    "Grow",
                    Group::Child,
                    Flex::get_grow(&child.layout),
                )
                .attached("Flex.Grow"),
                Field::number(
                    child,
                    Flex::shrink_property().as_property(),
                    "Shrink",
                    Group::Child,
                    Flex::get_shrink(&child.layout),
                )
                .attached("Flex.Shrink"),
            ]);
        }
    }
}
