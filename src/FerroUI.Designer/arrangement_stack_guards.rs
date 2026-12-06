//! Runtime geometry eligibility for a managed Stack gap draft.
use super::super::rounding;
use crate::layout_property::LayoutTarget;
use ferroui_base::layout::{LayoutHelper, Layoutable, MinMax};
use ferroui_base::styling::{Container, ContainerSizing};
use ferroui_base::{Size, Visual};
use ferroui_controls::{ReversibleStackPanel, StackPanel};

pub(super) fn check_owner(owner: &LayoutTarget<'_>, stack: &StackPanel) -> Result<(), String> {
    owner.check_property(StackPanel::spacing_property().as_property(), "Spacing")?;
    check_stable(owner, StackPanel::orientation_property().as_property())?;
    if stack.downcast_ref::<ReversibleStackPanel>().is_some() {
        check_stable(
            owner,
            ReversibleStackPanel::reverse_order_property().as_property(),
        )?;
    }
    check_stable_geometry(owner)?;
    let layout = &owner.layout;
    let limits = MinMax::new(layout);
    let bounds = layout.bounds();
    let fixed = Size::new(limits.min_width, limits.min_height);
    let measured_fixed = if layout.use_layout_rounding() && !layout.use_winui_measure_rounding() {
        LayoutHelper::round_layout_size_up(fixed, LayoutHelper::get_layout_scale(layout))
    } else {
        fixed
    };
    if !layout.is_measure_valid()
        || !layout.is_arrange_valid()
        || Container::get_sizing(layout) != ContainerSizing::Normal
        || layout.min_width() > layout.max_width()
        || layout.min_height() > layout.max_height()
        || !fixed.width.is_finite()
        || fixed.width <= 0.0
        || limits.max_width != fixed.width
        || !fixed.height.is_finite()
        || fixed.height <= 0.0
        || limits.max_height != fixed.height
        || !rounding::close(bounds.width, measured_fixed.width)
        || !rounding::close(bounds.height, measured_fixed.height)
    {
        return Err("Equal Gaps needs a Stack group with fixed measured width and height".into());
    }
    Ok(())
}

pub(super) fn check_child(target: &LayoutTarget<'_>) -> Result<(), String> {
    let layout = &target.layout;
    if !layout
        .get_type()
        .module_path()
        .starts_with("ferroui_controls::")
    {
        return Err(
            "A custom child owns its arrangement. Equal Gaps needs native Stack item geometry."
                .into(),
        );
    }
    if !layout.is_measure_valid() {
        return Err("Wait for the Stack item to finish measuring".into());
    }
    check_stable_geometry(target)
}

fn check_stable_geometry(target: &LayoutTarget<'_>) -> Result<(), String> {
    for property in [
        Layoutable::width_property().as_property(),
        Layoutable::height_property().as_property(),
        Layoutable::min_width_property().as_property(),
        Layoutable::max_width_property().as_property(),
        Layoutable::min_height_property().as_property(),
        Layoutable::max_height_property().as_property(),
        Layoutable::margin_property().as_property(),
        Layoutable::horizontal_alignment_property().as_property(),
        Layoutable::vertical_alignment_property().as_property(),
        Layoutable::use_layout_rounding_property().as_property(),
        Layoutable::use_winui_measure_rounding_property().as_property(),
        Visual::flow_direction_property().as_property(),
        Visual::is_visible_property().as_property(),
        Visual::render_transform_property().as_property(),
        Visual::render_transform_origin_property().as_property(),
    ] {
        check_stable(target, property)?;
    }
    Ok(())
}

pub(super) fn check_stable(
    target: &LayoutTarget<'_>,
    property: &'static ferroui_base::FerroProperty,
) -> Result<(), String> {
    let name = property.name();
    target.check_runtime_property(property, name)?;
    if target
        .rust
        .is_some_and(|(_, mapped)| mapped.expressions.contains_key(name))
    {
        return Err(format!(
            "Computed Rust {name} has no stable measured geometry for Equal Gaps"
        ));
    }
    Ok(())
}
