//! Reviewed size matching for native Canvas controls with a predictable allocation.
use super::ArrangementAxis;
use super::geometry::{Draft, Position};
use super::rounding;
use super::source::{check_horizontal_anchors, check_vertical_anchors};
use crate::layout_property::LayoutTarget;
use crate::{DesignerSession, LayoutMatch};
use ferroui_base::FerroProperty;
use ferroui_base::layout::Layoutable;
use ferroui_base::styling::{Container, ContainerSizing};
use ferroui_controls::{Border, Canvas, Decorator, Grid, StackPanel};
use ferroui_designer_core::{Edit, NodeId};
use ferroui_designer_tools::{Point, Rect};
use std::collections::BTreeMap;

pub(super) fn plan(
    session: &DesignerSession,
    owner: NodeId,
    selection: &[NodeId],
    targets: &BTreeMap<NodeId, LayoutTarget<'_>>,
    bounds: &[(NodeId, Rect)],
    mode: LayoutMatch,
) -> Result<(Draft, Vec<Edit>), String> {
    let reference = targets[&selection[0]].layout.bounds();
    let transform =
        crate::workspace_tools::measure(session, owner, Some(selection[0]))?.to_artboard;
    let mut items = Vec::with_capacity(bounds.len());
    for &(node, before) in bounds {
        let target = &targets[&node];
        let logical = target.layout.bounds();
        if target.layout.render_transform().is_some()
            || transform.m12 != 0.0
            || transform.m21 != 0.0
            || transform.m11 <= 0.0
            || transform.m22 <= 0.0
            || !rounding::close(before.width, logical.width * transform.m11)
            || !rounding::close(before.height, logical.height * transform.m22)
        {
            return Err("Reviewed size matching needs an unrotated Canvas and controls without render transforms".into());
        }
        let change_width = mode.width() && logical.width != reference.width;
        let change_height = mode.height() && logical.height != reference.height;
        if !change_width && !change_height {
            items.push(Position {
                node,
                before,
                after: before,
                delta: Point::default(),
            });
            continue;
        }
        check_target(target)?;
        rounding::check_size_origin(&target.layout, change_width, change_height)?;
        let width = if change_width {
            reference.width
        } else {
            logical.width
        };
        let height = if change_height {
            reference.height
        } else {
            logical.height
        };
        Dimension::width(&target.layout).check(target, width, change_width)?;
        Dimension::height(&target.layout).check(target, height, change_height)?;
        if change_width {
            check_horizontal_anchors(target)?;
        }
        if change_height {
            check_vertical_anchors(target)?;
        }
        let after = Rect::new(
            before.x,
            before.y,
            width * transform.m11,
            height * transform.m22,
        );
        after.validate().map_err(|error| error.to_string())?;
        items.push(Position {
            node,
            before,
            after,
            delta: Point::default(),
        });
    }
    let edits = session.plan_match_selection_size_for(selection, mode)?;
    let axis = match mode {
        LayoutMatch::Width => ArrangementAxis::Horizontal,
        LayoutMatch::Height => ArrangementAxis::Vertical,
        LayoutMatch::Size => ArrangementAxis::Both,
    };
    Ok((
        Draft {
            axis,
            gap: None,
            gaps: None,
            items,
        },
        edits,
    ))
}

fn check_target(target: &LayoutTarget<'_>) -> Result<(), String> {
    let layout = &target.layout;
    // These built-ins use core sizing and return the allocated size from
    // ArrangeOverride. Custom controls can return a smaller rectangle.
    if ![
        Border::TYPE,
        Canvas::TYPE,
        Decorator::TYPE,
        Grid::TYPE,
        StackPanel::TYPE,
    ]
    .into_iter()
    .any(|kind| std::ptr::eq(layout.get_type(), kind))
    {
        return Err("This control's native layout cannot predict its arranged size. Use its size properties in source.".into());
    }
    if Container::get_sizing(layout) != ContainerSizing::Normal {
        return Err("Reviewed size matching needs controls without container size queries".into());
    }
    if layout.margin() != Default::default() {
        return Err("Reviewed size matching currently needs controls with zero margin".into());
    }
    target.check_property(Layoutable::margin_property().as_property(), "Margin")?;
    Ok(())
}

struct Dimension {
    property: &'static FerroProperty,
    minimum: &'static FerroProperty,
    maximum: &'static FerroProperty,
    effective: f64,
    min: f64,
    max: f64,
}

impl Dimension {
    fn width(layout: &Layoutable) -> Self {
        Self {
            property: Layoutable::width_property().as_property(),
            minimum: Layoutable::min_width_property().as_property(),
            maximum: Layoutable::max_width_property().as_property(),
            effective: layout.width(),
            min: layout.min_width(),
            max: layout.max_width(),
        }
    }

    fn height(layout: &Layoutable) -> Self {
        Self {
            property: Layoutable::height_property().as_property(),
            minimum: Layoutable::min_height_property().as_property(),
            maximum: Layoutable::max_height_property().as_property(),
            effective: layout.height(),
            min: layout.min_height(),
            max: layout.max_height(),
        }
    }

    fn check(&self, target: &LayoutTarget<'_>, desired: f64, changed: bool) -> Result<(), String> {
        let name = self.property.name();
        for property in [self.property, self.minimum, self.maximum] {
            target.check_property(property, property.name())?;
        }
        let (min, max) = (self.min, self.max);
        if !min.is_finite() || max.is_nan() || max < min {
            return Err(format!("{name} has inconsistent native size constraints"));
        }
        if changed {
            if desired < min || desired > max {
                return Err(format!(
                    "{name} cannot match the reference within this control's minimum and maximum constraints"
                ));
            }
            if !rounding::on_grid(&target.layout, desired) {
                return Err(format!(
                    "{name} cannot match the reference on this control's rounded pixel grid"
                ));
            }
        } else {
            let fixed = if self.effective.is_finite() {
                self.effective.clamp(min, max)
            } else if min == max {
                min
            } else {
                f64::NAN
            };
            if !rounding::close(fixed, desired) {
                return Err(format!(
                    "The unchanged {name} may reflow. Set an explicit {name} before matching."
                ));
            }
        }
        Ok(())
    }
}
