//! Native panel allocation rules for the dimensions a designer may describe as Fill.
use ferroui_base::layout::{Layoutable, Orientation};
use ferroui_base::{Size, Visual};
use ferroui_controls::flex_panel::{Flex, FlexAlignItems, FlexDirection, FlexPanel};
use ferroui_controls::presenters::ScrollContentPresenter;
use ferroui_controls::{Border, Canvas, Control, Dock, DockPanel, Grid, StackPanel, WrapPanel};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum SizeAxis {
    Width,
    Height,
}

impl SizeAxis {
    pub(crate) fn extent(self, size: Size) -> f64 {
        match self {
            Self::Width => size.width,
            Self::Height => size.height,
        }
    }

    fn is_main(self, orientation: Orientation) -> bool {
        matches!(
            (self, orientation),
            (Self::Width, Orientation::Horizontal) | (Self::Height, Orientation::Vertical)
        )
    }
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum AxisBehavior {
    Canvas,
    GridSlot,
    GridAuto,
    StackMain,
    StackCross,
    DockMain,
    DockSlot,
    WrapMain,
    WrapLine,
    FlexMain,
    FlexCross,
    FlexManagedCross,
    ScrollExtent,
    ScrollViewport,
    OverlaySlot,
    Unknown,
}

impl AxisBehavior {
    pub(crate) fn description(self) -> &'static str {
        self.fill_limitation().unwrap_or(match self {
            Self::GridSlot => "Grid allocates the occupied track slot",
            Self::StackCross => "StackPanel allocates its cross-axis slot",
            Self::DockSlot => "DockPanel allocates its remaining slot",
            Self::WrapLine => "WrapPanel allocates the item's line slot",
            Self::FlexCross => "FlexPanel allocates its stretched cross-axis line slot",
            Self::ScrollViewport => "ScrollViewer allocates its bounded viewport axis",
            Self::OverlaySlot => "Border allocates its content slot",
            _ => "The parent manages this axis",
        })
    }

    pub(crate) fn content_sized(self) -> bool {
        matches!(self, Self::Canvas | Self::StackMain | Self::DockMain)
    }

    pub(crate) fn fill_limitation(self) -> Option<&'static str> {
        Some(match self {
            Self::Canvas => "Canvas gives children their desired size",
            Self::GridAuto => "Auto Grid tracks derive their extent from content",
            Self::StackMain => "StackPanel uses each child's desired size along its stacking axis",
            Self::DockMain => "DockPanel uses the child's desired size along its docked edge",
            Self::WrapMain => "WrapPanel manages the main-axis line and item sizes",
            Self::FlexMain => {
                "FlexPanel allocates its main axis through Flex.Basis, Grow and Shrink"
            }
            Self::FlexManagedCross => {
                "FlexPanel's alignment currently assigns a content-sized cross-axis slot"
            }
            Self::ScrollExtent => {
                "ScrollViewer measures content without a finite limit on its scrolling axis"
            }
            Self::Unknown => "This owner has no verified fill allocation for this axis",
            _ => return None,
        })
    }
}

pub(crate) fn axis_behavior(
    child: &Layoutable,
    parent: Option<&Visual>,
    axis: SizeAxis,
) -> AxisBehavior {
    let Some(parent) = parent else {
        return AxisBehavior::Unknown;
    };
    if parent.downcast_ref::<Canvas>().is_some() {
        return AxisBehavior::Canvas;
    }
    if let Some(grid) = parent.downcast_ref::<Grid>() {
        let Some(child) = child.downcast_ref::<Control>() else {
            return AxisBehavior::Unknown;
        };
        return if auto_grid_slot(grid, child, axis) {
            AxisBehavior::GridAuto
        } else {
            AxisBehavior::GridSlot
        };
    }
    if let Some(stack) = parent.downcast_ref::<StackPanel>() {
        return if axis.is_main(stack.orientation()) {
            AxisBehavior::StackMain
        } else {
            AxisBehavior::StackCross
        };
    }
    if let Some(dock) = parent.downcast_ref::<DockPanel>() {
        let Some(child) = child.downcast_ref::<Control>() else {
            return AxisBehavior::Unknown;
        };
        let last = dock
            .children()
            .snapshot()
            .last()
            .is_some_and(|last| *last == child.to_ref());
        let allocated = (dock.last_child_fill() && last)
            || matches!(
                (axis, DockPanel::get_dock(child)),
                (SizeAxis::Width, Dock::Top | Dock::Bottom)
                    | (SizeAxis::Height, Dock::Left | Dock::Right)
            );
        return if allocated {
            AxisBehavior::DockSlot
        } else {
            AxisBehavior::DockMain
        };
    }
    if let Some(wrap) = parent.downcast_ref::<WrapPanel>() {
        return if axis.is_main(wrap.orientation()) {
            AxisBehavior::WrapMain
        } else {
            AxisBehavior::WrapLine
        };
    }
    if let Some(flex) = parent.downcast_ref::<FlexPanel>() {
        let orientation = match flex.direction() {
            FlexDirection::Row | FlexDirection::RowReverse => Orientation::Horizontal,
            FlexDirection::Column | FlexDirection::ColumnReverse => Orientation::Vertical,
        };
        return if axis.is_main(orientation) {
            AxisBehavior::FlexMain
        } else if Flex::get_align_self(child).unwrap_or_else(|| flex.align_items())
            == FlexAlignItems::Stretch
        {
            AxisBehavior::FlexCross
        } else {
            AxisBehavior::FlexManagedCross
        };
    }
    if let Some(scroll) = parent.downcast_ref::<ScrollContentPresenter>() {
        let scrolling = match axis {
            SizeAxis::Width => scroll.can_horizontally_scroll(),
            SizeAxis::Height => scroll.can_vertically_scroll(),
        };
        return if scrolling {
            AxisBehavior::ScrollExtent
        } else {
            AxisBehavior::ScrollViewport
        };
    }
    if parent.downcast_ref::<Border>().is_some() {
        return AxisBehavior::OverlaySlot;
    }
    AxisBehavior::Unknown
}

fn auto_grid_slot(grid: &Grid, child: &Control, axis: SizeAxis) -> bool {
    let auto = |count: usize, index: i32, span: i32, at: &dyn Fn(usize) -> bool| {
        if count == 0 {
            return false;
        }
        let first = (index.max(0) as usize).min(count - 1);
        let end = first + (span.max(1) as usize).min(count - first);
        (first..end).all(at)
    };
    match axis {
        SizeAxis::Width => {
            let columns = grid.column_definitions().snapshot();
            auto(
                columns.len(),
                Grid::get_column(child),
                Grid::get_column_span(child),
                &|index| columns[index].width().is_auto(),
            )
        }
        SizeAxis::Height => {
            let rows = grid.row_definitions().snapshot();
            auto(
                rows.len(),
                Grid::get_row(child),
                Grid::get_row_span(child),
                &|index| rows[index].height().is_auto(),
            )
        }
    }
}
