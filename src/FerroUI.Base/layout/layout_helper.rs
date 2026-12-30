use super::{Layoutable, MinMax};
use crate::utilities::MathUtilities;
use crate::{Point, Rect, Size, Thickness, Visual};

/// Provides helper methods needed for layout.
pub struct LayoutHelper;

impl LayoutHelper {
    /// Epsilon value used for certain layout calculations.
    /// Based on the value in WPF LayoutDoubleUtil.
    pub const LAYOUT_EPSILON: f64 = 0.00000153;

    /// Calculates a control's size based on its width, height, min-width,
    /// min-height, max-width and max-height.
    pub fn apply_layout_constraints(control: &Layoutable, constraints: Size) -> Size {
        Self::apply_layout_constraints_min_max(MinMax::new(control), constraints)
    }

    pub(crate) fn apply_layout_constraints_min_max(min_max: MinMax, constraints: Size) -> Size {
        Size::new(
            MathUtilities::clamp(constraints.width, min_max.min_width, min_max.max_width),
            MathUtilities::clamp(constraints.height, min_max.min_height, min_max.max_height),
        )
    }

    /// Measures a child with padding and a border, returning the desired
    /// size including them.
    /// The measure hold of an element that measures `control` as [`Self::measure_child_with_border`]
    /// does: the child's hold moved by the padding and the border (desktop-performance.md section
    /// 9.15); without a child, every size.
    pub fn measure_hold_with_border(
        control: Option<&Layoutable>,
        padding: Thickness,
        border_thickness: Thickness,
    ) -> Option<crate::layout::MeasureHold> {
        let around = Self::layout_border_insets(control, padding, border_thickness);
        match control {
            Some(control) => control
                .measure_hold()
                .map(|hold| hold.inflate(around.left + around.right, around.top + around.bottom)),
            None => Some(crate::layout::MeasureHold::ANY),
        }
    }

    pub fn measure_child_with_border(
        control: Option<&Layoutable>,
        available_size: Size,
        padding: Thickness,
        border_thickness: Thickness,
    ) -> Size {
        let around = Self::layout_border_insets(control, padding, border_thickness);

        match control {
            Some(control) => {
                control.measure(available_size.deflate(around));
                control.desired_size().inflate(around)
            }
            None => Size::default().inflate(around),
        }
    }

    /// Measures a child with padding, returning the desired size including
    /// the padding.
    pub fn measure_child(control: Option<&Layoutable>, available_size: Size, mut padding: Thickness) -> Size {
        // WinUI lays padding out at its authored size (`layout_border_insets`).
        if let Some(scale) = Self::is_parent_layout_rounded(control) {
            if !Self::parent_uses_winui_rounding(control) {
                padding = Self::round_layout_thickness(padding, scale);
            }
        }

        match control {
            Some(control) => {
                control.measure(available_size.deflate(padding));
                control.desired_size().inflate(padding)
            }
            None => Size::new(padding.left + padding.right, padding.bottom + padding.top),
        }
    }

    /// Arranges a child inside padding and a border.
    pub fn arrange_child_with_border(
        child: Option<&Layoutable>,
        available_size: Size,
        padding: Thickness,
        border_thickness: Thickness,
    ) -> Size {
        let around = Self::layout_border_insets(child, padding, border_thickness);
        Self::arrange_child_internal(child, available_size, around)
    }

    /// Arranges a child inside padding.
    pub fn arrange_child(child: Option<&Layoutable>, available_size: Size, mut padding: Thickness) -> Size {
        if let Some(scale) = Self::is_parent_layout_rounded(child) {
            if !Self::parent_uses_winui_rounding(child) {
                padding = Self::round_layout_thickness(padding, scale);
            }
        }
        Self::arrange_child_internal(child, available_size, padding)
    }

    fn arrange_child_internal(child: Option<&Layoutable>, available_size: Size, padding: Thickness) -> Size {
        if let Some(child) = child {
            child.arrange(Rect::from_size(available_size).deflate_thickness(padding));
        }
        available_size
    }

    /// The insets of a child inside padding and a border: as before the WinUI option existed,
    /// except that WinUI lays padding out at its authored size and rounds the painted border on
    /// each side.
    #[inline]
    fn layout_border_insets(child: Option<&Layoutable>, padding: Thickness, border: Thickness) -> Thickness {
        let Some(scale) = Self::is_parent_layout_rounded(child) else {
            return padding + border;
        };
        let padding = if Self::parent_uses_winui_rounding(child) { padding } else { Self::round_layout_thickness(padding, scale) };
        padding + Self::round_layout_thickness(border, scale)
    }

    /// Returns the layout scale of the child's parent if the parent uses
    /// layout rounding.
    fn is_parent_layout_rounded(child: Option<&Layoutable>) -> Option<f64> {
        let parent = child?.visual_parent()?;
        let parent = parent.downcast_ref::<Layoutable>()?;
        if !parent.use_layout_rounding() {
            return None;
        }
        Some(Self::get_layout_scale(parent))
    }

    /// Whether the child's layout-rounded parent uses the WinUI rounding: the load of one flag
    /// until an element of the process sets the option (`Layoutable::use_winui_measure_rounding`),
    /// and the read of the parent's option out of line after that.
    #[inline]
    fn parent_uses_winui_rounding(child: Option<&Layoutable>) -> bool {
        Layoutable::winui_measure_rounding_in_use() && Self::parent_uses_winui_rounding_held(child)
    }

    #[cold]
    #[optimize(size)]
    #[inline(never)]
    fn parent_uses_winui_rounding_held(child: Option<&Layoutable>) -> bool {
        child
            .and_then(|child| child.visual_parent())
            .and_then(|parent| parent.downcast_ref::<Layoutable>().map(Layoutable::use_winui_measure_rounding))
            .unwrap_or(false)
    }

    /// Invalidates measure for the control and all of its visual descendants.
    pub fn invalidate_self_and_children_measure(control: &Layoutable) {
        // An element whose subtree was invalidated by this walk and not measured since is
        // skipped with its subtree (FerroUI deviation, desktop-performance.md section 9.21):
        // upstream walks the subtree of every element whose visual parent changes, so a tree
        // built from the leaves up was walked once for every level above each element.
        fn inner(target: &Visual) {
            let layoutable = target.downcast_ref::<Layoutable>();
            if let Some(layoutable) = layoutable {
                if layoutable.subtree_measure_invalid() {
                    return;
                }
                layoutable.invalidate_measure();
            }
            if let Some(children) = target.visual_children_snapshot() {
                for child in children.iter() {
                    inner(child);
                }
            }
            if let Some(layoutable) = layoutable {
                layoutable.set_subtree_measure_invalid(!layoutable.is_measure_valid());
            }
        }
        inner(control);
    }

    /// Obtains the layout scale of the given control, based on its layout
    /// root.
    pub fn get_layout_scale(control: &Layoutable) -> f64 {
        control.layout_scaling_of_presentation_source().unwrap_or(1.0)
    }

    pub(crate) fn round_winui_measure_constraint(size: Size, dpi_scale: f64) -> Size {
        // WinUI's layout size is single precision. Its pixel conversion and
        // floor use doubles, then the result crosses the float boundary again.
        fn round_axis(value: f64, scale: f64) -> f64 {
            let value = value as f32;
            let rounded = if value.is_finite() {
                ((f64::from(value) * scale).floor() / scale) as f32
            } else {
                value
            };
            f64::from(rounded)
        }
        Size::new(round_axis(size.width, dpi_scale), round_axis(size.height, dpi_scale))
    }

    /// Rounds a WinUI layout dimension to the nearest physical pixel.
    pub(crate) fn round_winui_dimension(value: f64, scale: f64) -> f64 {
        // WinUI rounds single-precision layout values in double-precision
        // pixel coordinates. Keep the snapped size in native DIP precision.
        (f64::from(value as f32) * scale).round() / scale
    }

    /// Rounds a layout size to physical pixels using WinUI layout precision.
    pub fn round_winui_size(size: Size, scale: f64) -> Size {
        Size::new(Self::round_winui_dimension(size.width, scale), Self::round_winui_dimension(size.height, scale))
    }

    // The WinUI measure rounding (`Layoutable::use_winui_measure_rounding`) is rare: its steps of
    // the measure and the arrange of every element are cold calls, so that the path of an element
    // without it is the one it was before the option existed.

    /// The limits and the constraint of a measure under WinUI rounding.
    #[cold]
    #[optimize(size)]
    #[inline(never)]
    pub(crate) fn winui_measure_inputs(min_max: crate::layout::MinMax, available: Size, scale: f64) -> (crate::layout::MinMax, Size) {
        (min_max.round_for_winui(scale), Self::round_winui_measure_constraint(available, scale))
    }

    /// The arranged size and the available size of an arrange under WinUI rounding.
    #[cold]
    #[optimize(size)]
    #[inline(never)]
    pub(crate) fn winui_arrange_sizes(
        min_max: crate::layout::MinMax,
        size: Size,
        available: Size,
        scale: f64,
    ) -> (Size, Size) {
        let size = Self::apply_layout_constraints_min_max(min_max.round_for_winui(scale), size);
        (Self::round_winui_size(size, scale), Self::round_winui_size(available, scale))
    }

    /// A measured size under WinUI rounding.
    #[cold]
    #[optimize(size)]
    #[inline(never)]
    pub(crate) fn round_winui_size_cold(size: Size, scale: f64) -> Size {
        Self::round_winui_size(size, scale)
    }

    /// An arranged origin under WinUI rounding.
    #[cold]
    #[optimize(size)]
    #[inline(never)]
    pub fn round_winui_point(origin: crate::Point, scale: f64) -> crate::Point {
        crate::Point::new(Self::round_winui_dimension(origin.x, scale), Self::round_winui_dimension(origin.y, scale))
    }

    /// Rounds a size to an integer number of device pixels, rounding up.
    pub fn round_layout_size_up(size: Size, dpi_scale: f64) -> Size {
        // If DPI == 1, don't use DPI-aware rounding.
        if dpi_scale == 1.0 {
            Size::new(size.width.ceil(), size.height.ceil())
        } else {
            Size::new(
                (Self::round_to_8_digits(size.width) * dpi_scale).ceil() / dpi_scale,
                (Self::round_to_8_digits(size.height) * dpi_scale).ceil() / dpi_scale,
            )
        }
    }

    /// Rounds a thickness to integer numbers of device pixels.
    pub fn round_layout_thickness(thickness: Thickness, dpi_scale: f64) -> Thickness {
        // If DPI == 1, don't use DPI-aware rounding.
        if dpi_scale == 1.0 {
            Thickness::new(
                thickness.left.round_ties_even(),
                thickness.top.round_ties_even(),
                thickness.right.round_ties_even(),
                thickness.bottom.round_ties_even(),
            )
        } else {
            Thickness::new(
                (thickness.left * dpi_scale).round_ties_even() / dpi_scale,
                (thickness.top * dpi_scale).round_ties_even() / dpi_scale,
                (thickness.right * dpi_scale).round_ties_even() / dpi_scale,
                (thickness.bottom * dpi_scale).round_ties_even() / dpi_scale,
            )
        }
    }

    /// Rounds a point to integer device pixels.
    #[inline]
    pub fn round_layout_point(point: Point, dpi_scale: f64) -> Point {
        // If DPI == 1, don't use DPI-aware rounding.
        if dpi_scale == 1.0 {
            Point::new(point.x.round_ties_even(), point.y.round_ties_even())
        } else {
            Point::new(
                (point.x * dpi_scale).round_ties_even() / dpi_scale,
                (point.y * dpi_scale).round_ties_even() / dpi_scale,
            )
        }
    }

    /// Calculates the value to be used for layout rounding at high DPI by
    /// rounding the value up or down to the nearest pixel.
    pub fn round_layout_value(value: f64, dpi_scale: f64) -> f64 {
        // If DPI == 1, don't use DPI-aware rounding.
        if dpi_scale == 1.0 {
            value.round_ties_even()
        } else {
            (value * dpi_scale).round_ties_even() / dpi_scale
        }
    }

    /// Calculates the value to be used for layout rounding at high DPI by
    /// rounding the value up to the nearest pixel.
    pub fn round_layout_value_up(value: f64, dpi_scale: f64) -> f64 {
        // If DPI == 1, don't use DPI-aware rounding.
        if dpi_scale == 1.0 {
            value.ceil()
        } else {
            (Self::round_to_8_digits(value) * dpi_scale).ceil() / dpi_scale
        }
    }

    #[inline]
    fn round_to_8_digits(value: f64) -> f64 {
        // Round the value (towards zero) to avoid FP errors. This is needed
        // because if `value` has a floating point precision error (e.g.
        // 79.333333333333343) then when it's multiplied by `dpi_scale` and
        // rounded up, it will be rounded up to a value one greater than it
        // should be.
        if !value.is_finite() {
            return value;
        }
        (value * 1e8).trunc() / 1e8
    }

    /// Validates a render/layout scaling value, normalizing values close to
    /// one to exactly one. Panics on invalid values.
    pub fn validate_scaling(scaling: f64) -> f64 {
        if MathUtilities::is_negative_or_non_finite(scaling) || MathUtilities::is_zero(scaling) {
            crate::refuse!(Argument, return 1.0, "Invalid render scaling value {scaling}");
        }
        if MathUtilities::is_one(scaling) {
            // Ensure we've got exactly 1.0 and not an approximation, so that
            // layout hot paths can compare exactly.
            return 1.0;
        }
        scaling
    }
}
