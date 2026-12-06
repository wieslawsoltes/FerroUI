//! Check proposed Canvas placement against the native arrange slot and pixel rounding.
use ferroui_base::layout::{HorizontalAlignment, LayoutHelper, Layoutable, VerticalAlignment};
use ferroui_base::{Point, Size};
use ferroui_controls::Canvas;
use ferroui_designer_tools::Point as LayoutPoint;

const ROUNDING: &str = "Native layout rounding changes this placement. Turn off UseLayoutRounding to place it exactly.";
const WINUI: &str = "Reviewed arrangement cannot verify WinUI layout rounding. Turn off UseWinUiMeasureRounding to continue.";

pub(super) fn translation(layout: &Layoutable, delta: LayoutPoint) -> Result<LayoutPoint, String> {
    let slot = layout
        .previous_arrange()
        .ok_or("Wait for a measured Canvas arrangement")?;
    check_source_anchors(layout, slot, delta.x != 0.0, delta.y != 0.0)?;
    if !layout.use_layout_rounding() {
        return Ok(delta);
    }
    if layout.use_winui_measure_rounding() {
        return Err(WINUI.into());
    }
    let scale = LayoutHelper::get_layout_scale(layout);
    let delta = LayoutPoint::new(
        grid_value(delta.x, scale).ok_or(ROUNDING)?,
        grid_value(delta.y, scale).ok_or(ROUNDING)?,
    );
    verify_slot_move(
        layout,
        slot,
        Point::new(slot.x + delta.x, slot.y + delta.y),
        delta,
    )?;
    Ok(delta)
}

/// Verify a same-size native arrange slot translation with no source-anchor assumptions.
pub(super) fn verify_slot_move(
    layout: &Layoutable,
    slot: ferroui_base::Rect,
    next: Point,
    delta: LayoutPoint,
) -> Result<(), String> {
    if !layout.use_layout_rounding() || (delta.x == 0.0 && delta.y == 0.0) {
        return Ok(());
    }
    if layout.use_winui_measure_rounding() {
        return Err(WINUI.into());
    }
    verify_rounded_slot(layout, slot, next, delta)
}

fn verify_rounded_slot(
    layout: &Layoutable,
    slot: ferroui_base::Rect,
    next: Point,
    delta: LayoutPoint,
) -> Result<(), String> {
    let scale = LayoutHelper::get_layout_scale(layout);
    let (leading, alignment) = rounded_arrange_insets(layout, slot, scale);
    let measured = layout.bounds();
    let round = if layout.use_winui_measure_rounding() {
        LayoutHelper::round_winui_point
    } else {
        LayoutHelper::round_layout_point
    };
    let before = round(slot.position() + leading + alignment, scale);
    let after = round(next + leading + alignment, scale);
    if delta.x != 0.0 && (!close(before.x, measured.x) || !close(after.x, measured.x + delta.x))
        || delta.y != 0.0 && (!close(before.y, measured.y) || !close(after.y, measured.y + delta.y))
    {
        return Err(ROUNDING.into());
    }
    Ok(())
}

/// Solve the origin of a same-size arrange slot from an exact measured origin change.
pub(crate) fn slot_for_exact_translation(
    layout: &Layoutable,
    delta: LayoutPoint,
) -> Result<Point, String> {
    let slot = layout
        .previous_arrange()
        .ok_or("Wait for a measured Canvas arrangement")?;
    if !layout.use_layout_rounding() {
        return Ok(Point::new(slot.x + delta.x, slot.y + delta.y));
    }
    let scale = LayoutHelper::get_layout_scale(layout);
    let measured = layout.bounds();
    let (leading, alignment) = rounded_arrange_insets(layout, slot, scale);
    // Choose the center of the target physical pixel. Translating the raw
    // slot can otherwise keep a half-pixel tie whose parity changes on move.
    let next = Point::new(
        if delta.x == 0.0 {
            slot.x
        } else {
            grid_value(measured.x + delta.x, scale).ok_or(ROUNDING)? - alignment.x - leading.x
        },
        if delta.y == 0.0 {
            slot.y
        } else {
            grid_value(measured.y + delta.y, scale).ok_or(ROUNDING)? - alignment.y - leading.y
        },
    );
    verify_rounded_slot(layout, slot, next, delta)?;
    Ok(next)
}

fn rounded_arrange_insets(
    layout: &Layoutable,
    slot: ferroui_base::Rect,
    scale: f64,
) -> (Point, Point) {
    let margin = layout.margin();
    let rounded = LayoutHelper::round_layout_thickness(margin, scale);
    let available = Size::new(
        (slot.width - rounded.left - rounded.right).max(0.0),
        (slot.height - rounded.top - rounded.bottom).max(0.0),
    );
    let available = if layout.use_winui_measure_rounding() {
        LayoutHelper::round_winui_size(available, scale)
    } else {
        LayoutHelper::round_layout_size_up(available, scale)
    };
    let measured = layout.bounds();
    let offset_x = available.width - measured.width;
    let offset_y = available.height - measured.height;
    let x_slack = match layout.horizontal_alignment() {
        HorizontalAlignment::Left => 0.0,
        HorizontalAlignment::Right => offset_x,
        HorizontalAlignment::Center | HorizontalAlignment::Stretch => offset_x / 2.0,
    };
    let y_slack = match layout.vertical_alignment() {
        VerticalAlignment::Top => 0.0,
        VerticalAlignment::Bottom => offset_y,
        VerticalAlignment::Center | VerticalAlignment::Stretch => offset_y / 2.0,
    };
    (
        Point::new(margin.left, margin.top),
        Point::new(x_slack, y_slack),
    )
}

pub(super) fn check_size_origin(
    layout: &Layoutable,
    change_width: bool,
    change_height: bool,
) -> Result<(), String> {
    let slot = layout
        .previous_arrange()
        .ok_or("Wait for a measured Canvas arrangement")?;
    check_source_anchors(layout, slot, change_width, change_height)?;
    let mut origin = slot.position();
    if layout.use_layout_rounding() {
        if layout.use_winui_measure_rounding() {
            return Err(WINUI.into());
        }
        origin = LayoutHelper::round_layout_point(origin, LayoutHelper::get_layout_scale(layout));
    }
    // A verified, zero-margin control with a fixed dimension takes the entire
    // newly arranged slot on that axis, so its origin has no alignment slack.
    let actual = layout.bounds();
    if change_width && !close(origin.x, actual.x) || change_height && !close(origin.y, actual.y) {
        return Err(
            "The current Canvas slot has native origin slack that size matching cannot preserve"
                .into(),
        );
    }
    Ok(())
}

pub(super) fn on_grid(layout: &Layoutable, value: f64) -> bool {
    if !layout.use_layout_rounding() {
        return value.is_finite();
    }
    grid_value(value, LayoutHelper::get_layout_scale(layout)).is_some()
}

pub(super) fn close(left: f64, right: f64) -> bool {
    (left - right).abs() <= LayoutHelper::LAYOUT_EPSILON
}

fn check_source_anchors(
    layout: &Layoutable,
    slot: ferroui_base::Rect,
    x: bool,
    y: bool,
) -> Result<(), String> {
    let left = Canvas::get_left(layout);
    let top = Canvas::get_top(layout);
    if x && !left.is_nan() && left != slot.x || y && !top.is_nan() && top != slot.y {
        Err(
            "The Canvas position is still changing. Review the current measured layout again."
                .into(),
        )
    } else {
        Ok(())
    }
}

fn grid_value(value: f64, scale: f64) -> Option<f64> {
    let pixels = value * scale;
    let rounded = pixels.round();
    (pixels.is_finite() && scale > 0.0 && close(pixels, rounded)).then_some(rounded / scale)
}

#[cfg(test)]
#[test]
fn unwrap_canvas_slot_preserves_origin_with_both_rounding_modes() {
    use ferroui_base::{Rect, Thickness};
    use ferroui_controls::testing::{TestServices, UnitTestApplication};
    use ferroui_controls::Border;

    let _app = UnitTestApplication::start(TestServices::default());
    for winui in [false, true] {
        let child = Border::new();
        child.set_width(20.0);
        child.set_height(14.0);
        child.set_horizontal_alignment(HorizontalAlignment::Left);
        child.set_vertical_alignment(VerticalAlignment::Top);
        child.set_margin(Thickness::new(0.5, 0.5, 0.0, 0.0));
        child.set_use_winui_measure_rounding(winui);
        child.measure(Size::new(40.0, 40.0));
        child.arrange(Rect::new(0.0, 0.0, 22.0, 18.0));
        let before = child.bounds();
        let slot = slot_for_exact_translation(&child, LayoutPoint::new(-7.0, 11.0)).unwrap();
        child.arrange(Rect::new(slot.x, slot.y, 22.0, 18.0));
        let after = child.bounds();
        assert!(close(after.x, before.x - 7.0));
        assert!(close(after.y, before.y + 11.0));
        assert_eq!(before.size(), after.size());
    }
}
