//! Direct layout-algorithm microbenchmarks for `StackLayout`, `UniformGridLayout`, `FlowLayout`,
//! and `LinedFlowLayout` (both regular measured mode and metadata fast-path mode).
//!
//! Isolates pure layout measure/arrange calculation over a lightweight synthetic
//! `VirtualizingLayoutContext` host (pre-allocated control pool, zero XAML binding overhead).

use ferroui_base::{BoxedValue, Point, Rect, Ref, Size};
use ferroui_benchmarks::harness::Registry;
use ferroui_controls::testing::{TestServices, UnitTestApplication, UnitTestApplicationScope};
use ferroui_controls::{Border, Control};
use ferroui_controls_repeater::layouts::{
    ElementRealizationOptions, FlowLayout, FlowLayoutLineAlignment, Layout, LayoutContext,
    LayoutContextHost, LinedFlowLayout, LinedFlowLayoutItemsStretch, StackLayout,
    UniformGridLayout, UniformGridLayoutItemsStretch, VirtualizingLayout,
    VirtualizingLayoutContext,
};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

const PASS_OPERATIONS: u32 = 2_000;
const ITEM_COUNT: i32 = 10_000;
const VIEWPORT_WIDTH: f64 = 800.0;
const VIEWPORT_HEIGHT: f64 = 500.0;

struct SyntheticHost {
    item_count: Cell<i32>,
    realization_rect: Cell<Rect>,
    visible_rect: Cell<Rect>,
    layout_origin: Cell<Point>,
    layout_state: RefCell<Option<BoxedValue>>,
    pool: RefCell<Vec<Ref<Control>>>,
}

impl SyntheticHost {
    fn new(item_count: i32, card_width: f64, card_height: f64) -> Rc<Self> {
        let mut pool = Vec::with_capacity(320);
        for _ in 0..320 {
            let border = Border::new();
            border.set_width(card_width);
            border.set_height(card_height);
            pool.push(border.upcast());
        }
        Rc::new(Self {
            item_count: Cell::new(item_count),
            realization_rect: Cell::new(Rect::new(0.0, 0.0, VIEWPORT_WIDTH, VIEWPORT_HEIGHT * 3.0)),
            visible_rect: Cell::new(Rect::new(0.0, 0.0, VIEWPORT_WIDTH, VIEWPORT_HEIGHT)),
            layout_origin: Cell::new(Point::default()),
            layout_state: RefCell::new(None),
            pool: RefCell::new(pool),
        })
    }

    fn set_scroll_y(&self, y: f64) {
        let visible = Rect::new(0.0, y, VIEWPORT_WIDTH, VIEWPORT_HEIGHT);
        let top = (y - VIEWPORT_HEIGHT).max(0.0);
        let realization = Rect::new(0.0, top, VIEWPORT_WIDTH, VIEWPORT_HEIGHT * 3.0);
        self.visible_rect.set(visible);
        self.realization_rect.set(realization);
    }
}

impl LayoutContextHost for SyntheticHost {
    fn item_count(&self) -> i32 {
        self.item_count.get()
    }
    fn get_item_at(&self, _index: i32) -> Option<BoxedValue> {
        None
    }
    fn get_or_create_element_at(
        &self,
        _index: i32,
        _options: ElementRealizationOptions,
    ) -> Ref<Control> {
        if let Some(el) = self.pool.borrow_mut().pop() {
            el
        } else {
            let border = Border::new();
            border.set_width(128.0);
            border.set_height(64.0);
            border.upcast()
        }
    }
    fn recycle_element(&self, element: &Ref<Control>) {
        self.pool.borrow_mut().push(element.clone());
    }
    fn layout_state(&self) -> Option<BoxedValue> {
        self.layout_state.borrow().clone()
    }
    fn set_layout_state(&self, value: Option<BoxedValue>) {
        *self.layout_state.borrow_mut() = value;
    }
    fn realization_rect(&self) -> Rect {
        self.realization_rect.get()
    }
    fn visible_rect(&self) -> Rect {
        self.visible_rect.get()
    }
    fn layout_origin(&self) -> Point {
        self.layout_origin.get()
    }
    fn set_layout_origin(&self, value: Point) {
        self.layout_origin.set(value);
    }
}

#[derive(Clone, Copy)]
pub enum AlgorithmKind {
    Stack,
    UniformGrid,
    Flow,
    LinedFlowRegular,
    LinedFlowMetadata,
}

impl AlgorithmKind {
    const ALL: [Self; 5] = [
        Self::Stack,
        Self::UniformGrid,
        Self::Flow,
        Self::LinedFlowRegular,
        Self::LinedFlowMetadata,
    ];

    fn label(self) -> &'static str {
        match self {
            Self::Stack => "Stack",
            Self::UniformGrid => "UniformGrid",
            Self::Flow => "Flow",
            Self::LinedFlowRegular => "LinedFlow",
            Self::LinedFlowMetadata => "LinedFlowMetadata",
        }
    }

    fn build_layout(self) -> Ref<VirtualizingLayout> {
        match self {
            Self::Stack => {
                let layout = StackLayout::new();
                layout.set_spacing(8.0);
                layout.upcast()
            }
            Self::UniformGrid => {
                let layout = UniformGridLayout::new();
                layout.set_min_item_width(128.0);
                layout.set_min_item_height(64.0);
                layout.set_min_row_spacing(8.0);
                layout.set_min_column_spacing(8.0);
                layout.set_items_stretch(UniformGridLayoutItemsStretch::Fill);
                layout.upcast()
            }
            Self::Flow => {
                let layout = FlowLayout::new();
                layout.set_line_spacing(8.0);
                layout.set_min_item_spacing(8.0);
                layout.set_line_alignment(FlowLayoutLineAlignment::Start);
                layout.upcast()
            }
            Self::LinedFlowRegular => {
                let layout = LinedFlowLayout::new();
                layout.set_line_height(64.0);
                layout.set_line_spacing(8.0);
                layout.set_min_item_spacing(8.0);
                layout.set_items_stretch(LinedFlowLayoutItemsStretch::Fill);
                layout.upcast()
            }
            Self::LinedFlowMetadata => {
                let layout = LinedFlowLayout::new();
                layout.set_line_height(64.0);
                layout.set_line_spacing(8.0);
                layout.set_min_item_spacing(8.0);
                layout.set_items_stretch(LinedFlowLayoutItemsStretch::Fill);
                let minimums = Rc::new(vec![128.0_f64; ITEM_COUNT as usize]);
                let ratios = Rc::new(vec![2.0_f64; ITEM_COUNT as usize]);
                layout.items_info_requested(move |args| {
                    let _ = args.set_items_range_start_index(0);
                    let _ = args.set_desired_aspect_ratios(&ratios);
                    let _ = args.set_min_widths(&minimums);
                });
                layout.upcast()
            }
        }
    }
}

pub struct LayoutAlgorithmBenchmarks {
    kind: AlgorithmKind,
    host: Option<Rc<SyntheticHost>>,
    context: Option<Ref<VirtualizingLayoutContext>>,
    layout: Option<Ref<VirtualizingLayout>>,
    _app: UnitTestApplicationScope,
}

impl LayoutAlgorithmBenchmarks {
    pub fn new(kind: AlgorithmKind) -> Self {
        let app = UnitTestApplication::start(TestServices::styled_window());
        Self { kind, host: None, context: None, layout: None, _app: app }
    }

    pub fn setup(&mut self) {
        let host = SyntheticHost::new(ITEM_COUNT, 128.0, 64.0);
        let context = VirtualizingLayoutContext::with_host(host.clone());
        let layout = self.kind.build_layout();
        let base_ctx: Ref<LayoutContext> = context.clone().upcast();
        let base_layout: Ref<Layout> = layout.clone().upcast();
        base_layout.initialize_for_context(&base_ctx);
        let measured = base_layout.measure(&base_ctx, Size::new(VIEWPORT_WIDTH, f64::INFINITY));
        let _ = base_layout.arrange(&base_ctx, Size::new(VIEWPORT_WIDTH, measured.height));
        self.host = Some(host);
        self.context = Some(context);
        self.layout = Some(layout);
    }

    pub fn cleanup(&mut self) {
        if let (Some(layout), Some(context)) = (self.layout.take(), self.context.take()) {
            let base_ctx: Ref<LayoutContext> = context.upcast();
            let base_layout: Ref<Layout> = layout.upcast();
            base_layout.uninitialize_for_context(&base_ctx);
        }
        self.host = None;
    }

    /// Stationary measure+arrange passes at fixed scroll offset.
    pub fn stationary_measure_arrange(&self) -> f64 {
        let base_ctx: Ref<LayoutContext> = self.context.as_ref().unwrap().clone().upcast();
        let base_layout: Ref<Layout> = self.layout.as_ref().unwrap().clone().upcast();
        let mut total = 0.0;
        for _ in 0..PASS_OPERATIONS {
            let m = base_layout.measure(&base_ctx, Size::new(VIEWPORT_WIDTH, f64::INFINITY));
            let a = base_layout.arrange(&base_ctx, Size::new(VIEWPORT_WIDTH, m.height));
            total += a.height;
        }
        total
    }

    /// Progressive downward scroll (24 px per step) through the synthetic context.
    pub fn scroll_down_measure_arrange(&self) -> f64 {
        let host = self.host.as_ref().unwrap();
        let base_ctx: Ref<LayoutContext> = self.context.as_ref().unwrap().clone().upcast();
        let base_layout: Ref<Layout> = self.layout.as_ref().unwrap().clone().upcast();
        let mut total = 0.0;
        for step in 1..=PASS_OPERATIONS {
            host.set_scroll_y(f64::from(step) * 24.0);
            let m = base_layout.measure(&base_ctx, Size::new(VIEWPORT_WIDTH, f64::INFINITY));
            let a = base_layout.arrange(&base_ctx, Size::new(VIEWPORT_WIDTH, m.height));
            total += a.height;
        }
        total
    }

    /// Progressive upward scroll (24 px per step from y = 60,000 downward to 12,000).
    pub fn scroll_up_measure_arrange(&self) -> f64 {
        let host = self.host.as_ref().unwrap();
        let base_ctx: Ref<LayoutContext> = self.context.as_ref().unwrap().clone().upcast();
        let base_layout: Ref<Layout> = self.layout.as_ref().unwrap().clone().upcast();
        host.set_scroll_y(60_000.0);
        let m = base_layout.measure(&base_ctx, Size::new(VIEWPORT_WIDTH, f64::INFINITY));
        let _ = base_layout.arrange(&base_ctx, Size::new(VIEWPORT_WIDTH, m.height));

        let mut total = 0.0;
        for step in 1..=PASS_OPERATIONS {
            host.set_scroll_y((60_000.0 - f64::from(step) * 24.0).max(0.0));
            let m = base_layout.measure(&base_ctx, Size::new(VIEWPORT_WIDTH, f64::INFINITY));
            let a = base_layout.arrange(&base_ctx, Size::new(VIEWPORT_WIDTH, m.height));
            total += a.height;
        }
        total
    }
}

impl Drop for LayoutAlgorithmBenchmarks {
    fn drop(&mut self) {
        self.cleanup();
    }
}

pub fn register(registry: &mut Registry) {
    let mut class = registry.class("repeater", "LayoutAlgorithmBenchmarks");
    for kind in AlgorithmKind::ALL {
        let params = format!("Layout={}", kind.label());
        class
            .benchmark_with_iteration_setup(
                "stationary_measure_arrange",
                params.clone(),
                move || LayoutAlgorithmBenchmarks::new(kind),
                |b| {
                    b.cleanup();
                    b.setup();
                },
                |b| b.stationary_measure_arrange(),
            )
            .operations_per_invoke(PASS_OPERATIONS);
        class
            .benchmark_with_iteration_setup(
                "scroll_down_measure_arrange",
                params.clone(),
                move || LayoutAlgorithmBenchmarks::new(kind),
                |b| {
                    b.cleanup();
                    b.setup();
                },
                |b| b.scroll_down_measure_arrange(),
            )
            .operations_per_invoke(PASS_OPERATIONS);
        class
            .benchmark_with_iteration_setup(
                "scroll_up_measure_arrange",
                params,
                move || LayoutAlgorithmBenchmarks::new(kind),
                |b| {
                    b.cleanup();
                    b.setup();
                },
                |b| b.scroll_up_measure_arrange(),
            )
            .operations_per_invoke(PASS_OPERATIONS);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn layout_algorithm_benchmarks() {
        ferroui_benchmarks::harness::smoke_class(super::register, "LayoutAlgorithmBenchmarks");
    }
}
