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
    let scale = LayoutHelper::get_layout_scale(layout);
    let margin = layout.margin();
    let rounded = LayoutHelper::round_layout_thickness(margin, scale);
    let available = LayoutHelper::round_layout_size_up(
        Size::new(
            (slot.width - rounded.left - rounded.right).max(0.0),
            (slot.height - rounded.top - rounded.bottom).max(0.0),
        ),
        scale,
    );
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
    let raw = Point::new(
        slot.x + margin.left + x_slack,
        slot.y + margin.top + y_slack,
    );
    let before = LayoutHelper::round_layout_point(raw, scale);
    let after = LayoutHelper::round_layout_point(
        Point::new(
            next.x + margin.left + x_slack,
            next.y + margin.top + y_slack,
        ),
        scale,
    );
    if delta.x != 0.0 && (!close(before.x, measured.x) || !close(after.x, measured.x + delta.x))
        || delta.y != 0.0 && (!close(before.y, measured.y) || !close(after.y, measured.y + delta.y))
    {
        return Err(ROUNDING.into());
    }
    Ok(())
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
