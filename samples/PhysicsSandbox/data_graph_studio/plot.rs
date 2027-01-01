//! A bounded, theme-aware result plot. It renders evaluated values, never a synthetic preview.

use ferroui_base::controls::ResourceKey;
use ferroui_base::data::core::{ValueType, ValueTypes};
use ferroui_base::input::InputElementImpl;
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::LayoutableImpl;
use ferroui_base::media::immutable::{ImmutablePen, ImmutableSolidColorBrush};
use ferroui_base::media::{DrawingContext, IBrush, IPen, StreamGeometry};
use ferroui_base::platform::IGeometryContext;
use ferroui_base::reactive::Subscription;
use ferroui_base::{
    ferro_class, ferro_class_info, ferro_impl_classes, instantiate, FerroObjectImpl, Point, Rect,
    Ref, StyledElementImpl, VisualImpl,
};
use ferroui_controls::{Application, Control, ControlImpl};
use ferroui_nodegraph::{DataTree, GraphPreviewKind, Value};
use ferroui_view::ViewClass;
use std::cell::RefCell;
use std::rc::Rc;

const POINT_LIMIT: usize = 4096;

#[derive(Default)]
pub(super) struct PlotData {
    branches: Vec<Vec<[f64; 2]>>,
    bounds: Option<[f64; 4]>,
    closed: bool,
    pub point_count: usize,
    pub truncated: bool,
}

impl PlotData {
    pub fn from_tree(tree: &DataTree, kind: GraphPreviewKind) -> Self {
        let mut result = Self {
            closed: kind == GraphPreviewKind::ClosedCurve,
            ..Self::default()
        };
        if kind == GraphPreviewKind::Values {
            return result;
        }
        let mut scanned = 0usize;
        'branches: for (branch_index, (_, values)) in tree.branches().iter().enumerate() {
            if branch_index == POINT_LIMIT {
                result.truncated = true;
                break;
            }
            let mut points = Vec::new();
            for (index, value) in values.iter().enumerate() {
                if scanned == POINT_LIMIT {
                    result.truncated = true;
                    if !points.is_empty() {
                        result.branches.push(points);
                    }
                    break 'branches;
                }
                scanned += 1;
                let point = match value {
                    Value::Float(value) => Some([index as f64, *value]),
                    Value::Int(value) => Some([index as f64, *value as f64]),
                    Value::Vec2(point) => Some(*point),
                    Value::Vec3(point) => Some([point[0], point[1]]),
                    _ => None,
                };
                let Some([x, y]) = point.filter(|point| point.iter().all(|v| v.is_finite())) else {
                    if !points.is_empty() {
                        result.branches.push(std::mem::take(&mut points));
                    }
                    continue;
                };
                result.bounds = Some(match result.bounds {
                    Some([left, top, right, bottom]) => {
                        [left.min(x), top.min(y), right.max(x), bottom.max(y)]
                    }
                    None => [x, y, x, y],
                });
                points.push([x, y]);
                result.point_count += 1;
            }
            if !points.is_empty() {
                result.branches.push(points);
            }
        }
        result
    }

    pub fn has_points(&self) -> bool {
        self.point_count != 0
    }

    pub fn range_summary(&self) -> String {
        let Some([x0, y0, x1, y1]) = self.bounds else {
            return String::new();
        };
        format!(
            "x: {x0:.3} … {x1:.3}   ·   y: {y0:.3} … {y1:.3}{}",
            if self.truncated {
                "   ·   First 4,096 items"
            } else {
                ""
            }
        )
    }

    fn map(&self, point: [f64; 2], area: Rect) -> Point {
        let [x0, y0, x1, y1] = self.bounds.unwrap_or([0.0, 0.0, 1.0, 1.0]);
        // Normalize before subtracting so finite values near f64::MAX cannot
        // overflow the span or midpoint and leak NaNs into the renderer.
        let axis = |value: f64, low: f64, high: f64| {
            let magnitude = low.abs().max(high.abs()).max(f64::MIN_POSITIVE);
            let (low, high, value) = (low / magnitude, high / magnitude, value / magnitude);
            if low == high {
                0.0
            } else {
                (value - (low + high) * 0.5) / (high - low)
            }
        };
        let (x, y) = if self.closed {
            let magnitude = x0
                .abs()
                .max(x1.abs())
                .max(y0.abs())
                .max(y1.abs())
                .max(f64::MIN_POSITIVE);
            let dx = x1 / magnitude - x0 / magnitude;
            let dy = y1 / magnitude - y0 / magnitude;
            let span = dx.max(dy).max(f64::MIN_POSITIVE);
            let sx = if dx == 0.0 {
                f64::INFINITY
            } else {
                area.width / (dx / span)
            };
            let sy = if dy == 0.0 {
                f64::INFINITY
            } else {
                area.height / (dy / span)
            };
            let scale = sx.min(sy).min(area.width.max(area.height));
            (
                ((point[0] / magnitude - (x0 / magnitude + x1 / magnitude) * 0.5) / span) * scale,
                ((point[1] / magnitude - (y0 / magnitude + y1 / magnitude) * 0.5) / span) * scale,
            )
        } else {
            (
                axis(point[0], x0, x1) * area.width,
                axis(point[1], y0, y1) * area.height,
            )
        };
        Point::new(
            area.x + area.width * 0.5 + x,
            area.y + area.height * 0.5 - y,
        )
    }
}

fn theme_color(key: &str, fallback: u32) -> u32 {
    let Some(app) = Application::current() else {
        return fallback;
    };
    let Some(Some(value)) =
        app.try_get_resource(&ResourceKey::from(key), app.actual_theme_variant().as_ref())
    else {
        return fallback;
    };
    let Some(value) = ValueTypes::try_cast(&value, ValueType::of::<Option<Rc<dyn IBrush>>>())
    else {
        return fallback;
    };
    let Some(brush) = value
        .downcast_ref::<Option<Rc<dyn IBrush>>>()
        .and_then(Option::as_ref)
    else {
        return fallback;
    };
    let Some(solid) = brush.as_solid_color_brush() else {
        return fallback;
    };
    let color = solid.color().to_uint32();
    let alpha = (((color >> 24) as f64) * brush.opacity().clamp(0.0, 1.0)).round() as u32;
    (color & 0x00ff_ffff) | (alpha.min(255) << 24)
}

#[repr(C)]
pub(super) struct GraphResultPlot {
    base: Control,
    data: RefCell<Rc<PlotData>>,
    geometry: RefCell<Option<(u64, u64, Ref<StreamGeometry>)>>,
    theme_subscription: RefCell<Option<Subscription>>,
}

ferro_class!(GraphResultPlot: Control);
ferro_impl_classes!(GraphResultPlot: FerroObjectImpl, StyledElementImpl, LayoutableImpl, InteractiveImpl, InputElementImpl, ControlImpl);
ferro_class_info!(GraphResultPlot {
    new: GraphResultPlot::new
});

impl ViewClass for GraphResultPlot {
    fn create() -> Ref<Self> {
        Self::new()
    }
}

impl GraphResultPlot {
    pub fn new() -> Ref<Self> {
        let this = instantiate(Self {
            base: Control::construct(),
            data: RefCell::new(Rc::new(PlotData::default())),
            geometry: RefCell::new(None),
            theme_subscription: RefCell::new(None),
        });
        this.set_clip_to_bounds(true);
        if let Some(app) = Application::current() {
            let weak = this.downgrade();
            *this.theme_subscription.borrow_mut() =
                Some(app.actual_theme_variant_changed(move || {
                    if let Some(plot) = weak.upgrade() {
                        plot.invalidate_visual();
                    }
                }));
        }
        this
    }

    pub fn set_data(&self, data: Rc<PlotData>) {
        if Rc::ptr_eq(&self.data.borrow(), &data) {
            return;
        }
        *self.data.borrow_mut() = data;
        self.geometry.borrow_mut().take();
        self.invalidate_visual();
    }

    fn geometry(&self, data: &PlotData, area: Rect) -> Ref<StreamGeometry> {
        let key = (area.width.to_bits(), area.height.to_bits());
        if let Some((width, height, geometry)) = self.geometry.borrow().as_ref() {
            if (*width, *height) == key {
                return geometry.clone();
            }
        }
        let geometry = StreamGeometry::new();
        {
            let mut context = geometry.open();
            for branch in &data.branches {
                let Some(first) = branch.first() else {
                    continue;
                };
                context.begin_figure(data.map(*first, area), false);
                for point in branch.iter().skip(1) {
                    context.line_to(data.map(*point, area), true);
                }
                context.end_figure(data.closed && branch.len() > 2);
            }
        }
        *self.geometry.borrow_mut() = Some((key.0, key.1, geometry.clone()));
        geometry
    }
}

#[ferroui_base::ferro_override]
impl VisualImpl for GraphResultPlot {
    fn render(this: &Self, dc: &mut DrawingContext) {
        let bounds = this.bounds();
        if bounds.width <= 24.0 || bounds.height <= 24.0 {
            return;
        }
        let background: Rc<dyn IBrush> = Rc::new(ImmutableSolidColorBrush::from_uint32(
            theme_color("SolidBackgroundFillColorSecondaryBrush", 0xffee_eeee),
        ));
        let grid: Rc<dyn IPen> = Rc::new(ImmutablePen::from_uint32(
            theme_color("CardStrokeColorDefaultBrush", 0x2200_0000),
            1.0,
        ));
        let accent_color = theme_color("AccentFillColorDefaultBrush", 0xff00_78d4);
        let accent: Rc<dyn IPen> = Rc::new(ImmutablePen::from_uint32(accent_color, 2.0));
        let marker: Rc<dyn IBrush> = Rc::new(ImmutableSolidColorBrush::from_uint32(accent_color));
        dc.fill_rectangle(
            &background,
            Rect::new(0.0, 0.0, bounds.width, bounds.height),
            0.0,
        );
        let area = Rect::new(12.0, 12.0, bounds.width - 24.0, bounds.height - 24.0);
        for step in 0..=4 {
            let x = area.x + area.width * step as f64 / 4.0;
            let y = area.y + area.height * step as f64 / 4.0;
            dc.draw_line(&grid, Point::new(x, area.y), Point::new(x, area.bottom()));
            dc.draw_line(&grid, Point::new(area.x, y), Point::new(area.right(), y));
        }
        let data = this.data.borrow();
        if !data.has_points() {
            return;
        }
        let geometry = this.geometry(&data, area);
        dc.draw_geometry(None, Some(&accent), &geometry.upcast());
        for branch in &data.branches {
            if data.point_count <= 128 || branch.len() == 1 {
                for point in branch {
                    dc.draw_ellipse_at(Some(&marker), None, data.map(*point, area), 2.5, 2.5);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroui_nodegraph::DataPath;

    #[test]
    fn plot_keeps_branches_separate_rejects_nonfinite_and_bounds_work() {
        let mut tree = DataTree::new();
        tree.insert_branch(
            DataPath::from_slice(&[2]),
            vec![Value::Float(1.0), Value::Float(f64::NAN), Value::Float(3.0)],
        );
        tree.insert_branch(DataPath::from_slice(&[4]), vec![Value::Vec2([8.0, 9.0])]);
        let plot = PlotData::from_tree(&tree, GraphPreviewKind::Line);
        assert_eq!(plot.point_count, 3);
        assert_eq!(plot.branches.len(), 3);
        assert_eq!(plot.bounds, Some([0.0, 1.0, 8.0, 9.0]));
        let large = DataTree::from_list((0..5000).map(Value::Int).collect());
        let bounded = PlotData::from_tree(&large, GraphPreviewKind::Line);
        assert_eq!(bounded.point_count, POINT_LIMIT);
        assert!(bounded.truncated);
        let extreme = PlotData::from_tree(
            &DataTree::from_list(vec![Value::Float(-f64::MAX), Value::Float(f64::MAX)]),
            GraphPreviewKind::Line,
        );
        let point = extreme.map([1.0, f64::MAX], Rect::new(0.0, 0.0, 300.0, 200.0));
        assert!(point.x.is_finite() && point.y.is_finite());
    }
}
