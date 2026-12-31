//! Benchmarks for `ElementManager` sliding-window operations.
//!
//! Exercises forward scrolling (append back + discard front), reverse/upward scrolling
//! (prepend front + discard back), and collection insert/remove notifications across
//! realistic realized-window sizes (32 and 212 elements, matching StackLayout and
//! UniformGridLayout / FlowLayout viewports).

use ferroui_base::{BoxedValue, Point, Rect, Ref};
use ferroui_benchmarks::harness::Registry;
use ferroui_controls::testing::{TestServices, UnitTestApplication, UnitTestApplicationScope};
use ferroui_controls::{Border, Control, ItemsChangedEventArgs, ItemsView};
use ferroui_controls_repeater::layouts::{
    ElementManager, ElementRealizationOptions, LayoutContextHost, ScrollOrientation,
    VirtualizingLayoutContext,
};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

const SLIDING_OPERATIONS: u32 = 40_000;
const COLLECTION_OPERATIONS: u32 = 40_000;

struct BenchHost {
    item_count: Cell<i32>,
    realization_rect: Cell<Rect>,
    layout_origin: Cell<Point>,
    layout_state: RefCell<Option<BoxedValue>>,
    pool: RefCell<Vec<Ref<Control>>>,
}

impl BenchHost {
    fn new(item_count: i32, pool_capacity: usize) -> Rc<Self> {
        let mut pool = Vec::with_capacity(pool_capacity);
        for _ in 0..pool_capacity {
            pool.push(Border::new().upcast());
        }
        Rc::new(Self {
            item_count: Cell::new(item_count),
            realization_rect: Cell::new(Rect::new(0.0, 0.0, 800.0, 1500.0)),
            layout_origin: Cell::new(Point::default()),
            layout_state: RefCell::new(None),
            pool: RefCell::new(pool),
        })
    }
}

impl LayoutContextHost for BenchHost {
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
            Border::new().upcast()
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
    fn layout_origin(&self) -> Point {
        self.layout_origin.get()
    }
    fn set_layout_origin(&self, value: Point) {
        self.layout_origin.set(value);
    }
}

pub struct ElementManagerBenchmarks {
    window_size: i32,
    host: Option<Rc<BenchHost>>,
    context: Option<Ref<VirtualizingLayoutContext>>,
    manager: Option<ElementManager>,
    _app: UnitTestApplicationScope,
}

impl ElementManagerBenchmarks {
    pub fn new(window_size: i32) -> Self {
        let app = UnitTestApplication::start(TestServices::styled_window());
        Self { window_size, host: None, context: None, manager: None, _app: app }
    }

    fn setup_at(&mut self, first_index: i32) {
        let host = BenchHost::new(200_000, (self.window_size as usize) + 32);
        let context = VirtualizingLayoutContext::with_host(host.clone());
        let manager = ElementManager::new();
        manager.set_context(&context);
        for offset in 0..self.window_size {
            let idx = first_index + offset;
            manager.ensure_element_realized(true, idx);
            manager.set_layout_bounds_for_range_index(
                offset,
                Rect::new(0.0, f64::from(idx) * 72.0, 128.0, 64.0),
            );
        }
        self.host = Some(host);
        self.context = Some(context);
        self.manager = Some(manager);
    }

    pub fn setup_forward(&mut self) {
        self.setup_at(0);
    }

    pub fn setup_reverse(&mut self) {
        self.setup_at(100_000);
    }

    pub fn setup_collection(&mut self) {
        self.setup_at(500);
    }

    /// Forward sliding window: append at back, discard from front (downward scroll).
    pub fn forward_window_slide(&self) -> i32 {
        let manager = self.manager.as_ref().expect("setup ran");
        let w = self.window_size;
        for step in 0..SLIDING_OPERATIONS as i32 {
            let next_idx = w + step;
            manager.ensure_element_realized(true, next_idx);
            manager.set_layout_bounds_for_data_index(
                next_idx,
                Rect::new(0.0, f64::from(next_idx) * 72.0, 128.0, 64.0),
            );
            manager.clear_range(0, 1);
        }
        manager.realized_element_count()
    }

    /// Reverse sliding window: prepend at front, discard from back (upward scroll).
    pub fn reverse_window_slide(&self) -> i32 {
        let manager = self.manager.as_ref().expect("setup ran");
        let start = 100_000;
        let w = self.window_size;
        for step in 1..=SLIDING_OPERATIONS as i32 {
            let prev_idx = start - step;
            manager.ensure_element_realized(false, prev_idx);
            manager.set_layout_bounds_for_data_index(
                prev_idx,
                Rect::new(0.0, f64::from(prev_idx) * 72.0, 128.0, 64.0),
            );
            manager.clear_range(w, 1);
        }
        manager.realized_element_count()
    }

    /// Repeated `on_begin_measure` discard scan across a stationary window.
    pub fn begin_measure_stationary(&self) -> i32 {
        let manager = self.manager.as_ref().expect("setup ran");
        let host = self.host.as_ref().expect("setup ran");
        host.realization_rect
            .set(Rect::new(0.0, 0.0, 800.0, f64::from(self.window_size) * 72.0));
        for _ in 0..SLIDING_OPERATIONS {
            manager.on_begin_measure(ScrollOrientation::Vertical);
        }
        manager.realized_element_count()
    }

    /// Insert + remove inside realized window via `data_source_changed`.
    pub fn collection_insert_remove_inside_window(&self) -> i32 {
        let manager = self.manager.as_ref().expect("setup ran");
        let one: [Option<BoxedValue>; 1] = [Some(Rc::new(0i32))];
        let add_args = ItemsChangedEventArgs::add(ItemsView::from_slice(&one), 510);
        let rem_args = ItemsChangedEventArgs::remove(ItemsView::from_slice(&one), 510);
        for _ in 0..COLLECTION_OPERATIONS {
            manager.data_source_changed(&add_args);
            manager.data_source_changed(&rem_args);
        }
        manager.realized_element_count()
    }
}

pub fn register(registry: &mut Registry) {
    let mut class = registry.class("repeater", "ElementManagerBenchmarks");
    for window_size in [32, 212] {
        let params = format!("WindowSize={window_size}");
        class
            .benchmark_with_iteration_setup(
                "forward_window_slide",
                params.clone(),
                move || ElementManagerBenchmarks::new(window_size),
                |b| b.setup_forward(),
                |b| b.forward_window_slide(),
            )
            .operations_per_invoke(SLIDING_OPERATIONS);
        class
            .benchmark_with_iteration_setup(
                "reverse_window_slide",
                params.clone(),
                move || ElementManagerBenchmarks::new(window_size),
                |b| b.setup_reverse(),
                |b| b.reverse_window_slide(),
            )
            .operations_per_invoke(SLIDING_OPERATIONS);
        class
            .benchmark_with_iteration_setup(
                "begin_measure_stationary",
                params.clone(),
                move || ElementManagerBenchmarks::new(window_size),
                |b| b.setup_forward(),
                |b| b.begin_measure_stationary(),
            )
            .operations_per_invoke(SLIDING_OPERATIONS);
        class
            .benchmark_with_iteration_setup(
                "collection_insert_remove_inside_window",
                params,
                move || ElementManagerBenchmarks::new(window_size),
                |b| b.setup_collection(),
                |b| b.collection_insert_remove_inside_window(),
            )
            .operations_per_invoke(COLLECTION_OPERATIONS);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn element_manager_benchmarks() {
        ferroui_benchmarks::harness::smoke_class(super::register, "ElementManagerBenchmarks");
    }
}
