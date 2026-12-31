//! Full end-to-end virtualization benchmarks for `ItemsRepeater` inside a `ScrollViewer` in an
//! 800×500 `Window`, matching `tests/FerroUI.TreeDataGrid.Benchmarks/virtualization_benchmarks.rs`.
//!
//! Covers all 5 built-in layout configurations (`Stack`, `UniformGrid`, `Flow`, `LinedFlow`, and
//! `LinedFlowMetadata`) across:
//! - Create & initial layout (1,000 and 10,000 items)
//! - Small 1 px vertical scrolls (2,000 steps)
//! - One-row 72 px vertical scrolls (1,000 steps)
//! - Fast 1,200 px jump scrolls across 10,000 items (500 steps)
//! - Reverse / upward vertical scrolls (1,000 steps)
//! - Reversing jitter scrolls (alternating 0 / 100 px, 2,000 steps)
//! - Forced stationary vertical layouts (`invalidate_measure` + `update_layout`, 2,000 steps)
//! - Collection insert/remove burst inside realized window (500 pairs)
//! - Collection move burst inside realized window (1,000 pairs)
//! - Layout switching across all 4 layouts (200 switches)
//! - Detach & reattach cycles (100 cycles)

use ferroui_base::collections::FerroList;
use ferroui_base::layout::VerticalAlignment;
use ferroui_base::media::immutable::ImmutableSolidColorBrush;
use ferroui_base::media::{Color, IBrush};
use ferroui_base::threading::Dispatcher;
use ferroui_base::{CornerRadius, Ref, Thickness, Vector};
#[cfg(feature = "layout-benchmarks")]
use ferroui_benchmarks::harness::Registry;
use ferroui_controls::presenters::ScrollContentPresenter;
use ferroui_controls::primitives::ScrollBarVisibility;
use ferroui_controls::templates::{
    FuncControlTemplate, FuncDataTemplate, FuncTemplateNameScopeExtensions, IControlTemplate,
    IDataTemplate,
};
use ferroui_controls::testing::{TestServices, UnitTestApplication, UnitTestApplicationScope};
use ferroui_controls::{Border, Control, ItemsSource, ScrollViewer, TextBlock, Window};
use ferroui_controls_repeater::layouts::{
    FlowLayout, FlowLayoutLineAlignment, Layout, LinedFlowLayout, LinedFlowLayoutItemsStretch,
    StackLayout, UniformGridLayout, UniformGridLayoutItemsStretch,
};
use ferroui_controls_repeater::ItemsRepeater;
use std::rc::Rc;

pub const SMALL_SCROLL_OPERATIONS: u32 = 400;
pub const ROW_SCROLL_OPERATIONS: u32 = 200;
pub const FAST_JUMP_OPERATIONS: u32 = 150;
pub const REVERSE_SCROLL_OPERATIONS: u32 = 200;
pub const JITTER_SCROLL_OPERATIONS: u32 = 400;
pub const STATIONARY_LAYOUT_OPERATIONS: u32 = 400;
pub const COLLECTION_EDIT_OPERATIONS: u32 = 150;
pub const COLLECTION_MOVE_OPERATIONS: u32 = 250;
pub const LAYOUT_SWITCH_OPERATIONS: u32 = 40;
pub const DETACH_REATTACH_OPERATIONS: u32 = 40;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayoutKind {
    Stack,
    UniformGrid,
    Flow,
    LinedFlow,
    LinedFlowMetadata,
}

impl LayoutKind {
    pub const ALL: [Self; 5] = [
        Self::Stack,
        Self::UniformGrid,
        Self::Flow,
        Self::LinedFlow,
        Self::LinedFlowMetadata,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Stack => "Stack",
            Self::UniformGrid => "UniformGrid",
            Self::Flow => "Flow",
            Self::LinedFlow => "LinedFlow",
            Self::LinedFlowMetadata => "LinedFlowMetadata",
        }
    }
}

fn card_template() -> Rc<dyn IDataTemplate> {
    let bg: Rc<dyn IBrush> = Rc::new(ImmutableSolidColorBrush::new(Color::from_argb(
        0x24, 0x4C, 0x8B, 0xF5,
    )));
    let border_brush: Rc<dyn IBrush> = Rc::new(ImmutableSolidColorBrush::new(Color::from_argb(
        0xFF, 0x4C, 0x8B, 0xF5,
    )));
    FuncDataTemplate::new(
        |_| true,
        move |data, _| {
            let border = Border::new();
            border.set_min_width(128.0);
            border.set_height(64.0);
            border.set_padding(Thickness::new(16.0, 8.0, 16.0, 8.0));
            border.set_corner_radius(CornerRadius::uniform(4.0));
            border.set_background(Some(bg.clone()));
            border.set_border_brush(Some(border_brush.clone()));
            border.set_border_thickness(Thickness::uniform(1.0));
            let text = TextBlock::new();
            text.set_vertical_alignment(VerticalAlignment::Center);
            if let Some(s) = data.as_ref().and_then(|d| d.downcast_ref::<String>()) {
                text.set_text(Some(s));
            }
            border.set_child(Some(text.upcast()));
            Some(border.upcast())
        },
        true,
    )
}

fn scroll_viewer_template() -> Rc<dyn IControlTemplate> {
    FuncControlTemplate::for_type::<ScrollViewer>(|_, scope| {
        let presenter = ScrollContentPresenter::new();
        presenter.set_name(Some("PART_ContentPresenter".to_string()));
        presenter.register_in_name_scope(&**scope).upcast()
    })
}

fn build_layout(kind: LayoutKind, items: &Rc<FerroList<String>>) -> Ref<Layout> {
    match kind {
        LayoutKind::Stack => {
            let layout = StackLayout::new();
            layout.set_spacing(8.0);
            layout.upcast()
        }
        LayoutKind::UniformGrid => {
            let layout = UniformGridLayout::new();
            layout.set_min_item_width(128.0);
            layout.set_min_item_height(64.0);
            layout.set_min_row_spacing(8.0);
            layout.set_min_column_spacing(8.0);
            layout.set_items_stretch(UniformGridLayoutItemsStretch::Fill);
            layout.upcast()
        }
        LayoutKind::Flow => {
            let layout = FlowLayout::new();
            layout.set_line_spacing(8.0);
            layout.set_min_item_spacing(8.0);
            layout.set_line_alignment(FlowLayoutLineAlignment::Start);
            layout.upcast()
        }
        LayoutKind::LinedFlow => {
            let layout = LinedFlowLayout::new();
            layout.set_line_height(64.0);
            layout.set_line_spacing(8.0);
            layout.set_min_item_spacing(8.0);
            layout.set_items_stretch(LinedFlowLayoutItemsStretch::Fill);
            layout.upcast()
        }
        LayoutKind::LinedFlowMetadata => {
            let layout = LinedFlowLayout::new();
            layout.set_line_height(64.0);
            layout.set_line_spacing(8.0);
            layout.set_min_item_spacing(8.0);
            layout.set_items_stretch(LinedFlowLayoutItemsStretch::Fill);
            let items_ref = Rc::downgrade(items);
            layout.items_info_requested(move |args| {
                if let Some(items) = items_ref.upgrade() {
                    let count = items.count();
                    let minimums = vec![128.0_f64; count];
                    let ratios = vec![2.0_f64; count];
                    let _ = args.set_items_range_start_index(0);
                    let _ = args.set_desired_aspect_ratios(&ratios);
                    let _ = args.set_min_widths(&minimums);
                }
            });
            layout.upcast()
        }
    }
}

pub struct VirtualizationBenchmarks {
    pub kind: LayoutKind,
    window: Option<Ref<Window>>,
    scroll: Option<Ref<ScrollViewer>>,
    repeater: Option<Ref<ItemsRepeater>>,
    items: Option<Rc<FerroList<String>>>,
    _app: UnitTestApplicationScope,
}

impl VirtualizationBenchmarks {
    pub fn new(kind: LayoutKind) -> Self {
        let app = UnitTestApplication::start(TestServices::styled_window());
        Self { kind, window: None, scroll: None, repeater: None, items: None, _app: app }
    }

    pub fn global_cleanup(&mut self) {
        self.cleanup_repeater();
    }

    fn window(&self) -> &Ref<Window> {
        self.window.as_ref().expect("setup created window")
    }

    fn scroll(&self) -> &Ref<ScrollViewer> {
        self.scroll.as_ref().expect("setup created scroll viewer")
    }

    fn repeater(&self) -> &Ref<ItemsRepeater> {
        self.repeater.as_ref().expect("setup created repeater")
    }

    fn items(&self) -> &Rc<FerroList<String>> {
        self.items.as_ref().expect("setup created items")
    }

    fn realized_count(&self) -> usize {
        self.repeater().realized_elements().len()
    }

    fn create_repeater(&mut self, item_count: usize, vertical_cache_length: f64) {
        let items = Rc::new(FerroList::from_items(
            (0..item_count).map(|i| format!("Item {i:05}")),
        ));
        let repeater = ItemsRepeater::new();
        repeater.set_horizontal_cache_length(1.0);
        repeater.set_vertical_cache_length(vertical_cache_length);
        repeater.set_data_template(Some(card_template()));
        repeater.set_layout(Some(build_layout(self.kind, &items)));
        repeater.set_items_source(Some(ItemsSource::from(items.clone())));

        // Match ControlCatalog's DataContext binding: update card TextBlock on ElementPrepared.
        let items_for_prep = Rc::downgrade(&items);
        let _prepared_sub = repeater.element_prepared(move |args| {
            if let Some(items) = items_for_prep.upgrade() {
                let idx = args.index;
                if idx >= 0 && (idx as usize) < items.count() {
                    let label = items.get(idx as usize);
                    if let Some(border) = args.element.cast::<Border>() {
                        if let Some(child) = border.child() {
                            if let Some(tb) = child.cast::<TextBlock>() {
                                tb.set_text(Some(&label));
                            }
                        }
                    }
                }
            }
        });

        let scroll = ScrollViewer::new();
        scroll.set_template(Some(scroll_viewer_template()));
        scroll.set_horizontal_scroll_bar_visibility(ScrollBarVisibility::Disabled);
        scroll.set_vertical_scroll_bar_visibility(ScrollBarVisibility::Auto);
        scroll.set_content(Some(Control::boxed(&repeater)));

        let window = Window::new();
        window.set_width(800.0);
        window.set_height(500.0);
        window.set_content(Some(Control::boxed(&scroll)));
        window.show();
        Dispatcher::ui_thread().run_jobs(None);
        window.update_layout();

        self.items = Some(items);
        self.repeater = Some(repeater);
        self.scroll = Some(scroll);
        self.window = Some(window);
    }

    pub fn cleanup_repeater(&mut self) {
        if let Some(window) = self.window.take() {
            window.close();
        }
        Dispatcher::ui_thread().run_jobs(None);
        self.repeater = None;
        self.scroll = None;
        self.items = None;
    }

    pub fn create_and_layout_1k(&mut self) -> usize {
        self.create_repeater(1_000, 2.0);
        let count = self.realized_count();
        self.cleanup_repeater();
        count
    }

    pub fn create_and_layout_10k(&mut self) -> usize {
        self.create_repeater(10_000, 2.0);
        let count = self.realized_count();
        self.cleanup_repeater();
        count
    }

    pub fn setup_default(&mut self) {
        self.cleanup_repeater();
        self.create_repeater(10_000, 2.0);
    }

    pub fn setup_mid_scroll(&mut self) {
        self.cleanup_repeater();
        self.create_repeater(10_000, 2.0);
        self.scroll().set_offset(Vector::new(0.0, 40_000.0));
        self.window().update_layout();
    }

    /// 1 px smooth vertical scrolls (wheel / trackpad drag).
    pub fn vertical_small_scrolls(&self) -> usize {
        let scroll = self.scroll();
        let window = self.window();
        for i in 1..=SMALL_SCROLL_OPERATIONS {
            scroll.set_offset(Vector::new(0.0, f64::from(i)));
            window.update_layout();
        }
        self.realized_count()
    }

    /// 72 px (one full card row) vertical scrolls.
    pub fn vertical_row_scrolls(&self) -> usize {
        let scroll = self.scroll();
        let window = self.window();
        for i in 1..=ROW_SCROLL_OPERATIONS {
            scroll.set_offset(Vector::new(0.0, f64::from(i) * 72.0));
            window.update_layout();
        }
        self.realized_count()
    }

    /// Large 1,200 px scrollbar-thumb jump scrolls wrapping through the 10,000-item extent.
    pub fn vertical_fast_jump_scrolls(&self) -> usize {
        let scroll = self.scroll();
        let window = self.window();
        let max_y = (scroll.extent().height - scroll.viewport().height).max(1_200.0);
        for i in 1..=FAST_JUMP_OPERATIONS {
            let y = (f64::from(i) * 1_200.0) % max_y;
            scroll.set_offset(Vector::new(0.0, y));
            window.update_layout();
        }
        self.realized_count()
    }

    /// Upward / reverse 36 px scrolls from mid-list (stresses front insertion & recycling).
    pub fn vertical_reverse_scrolls(&self) -> usize {
        let scroll = self.scroll();
        let window = self.window();
        let start = scroll.offset().y.max(36_000.0);
        for i in 1..=REVERSE_SCROLL_OPERATIONS {
            let y = (start - f64::from(i) * 36.0).max(0.0);
            scroll.set_offset(Vector::new(0.0, y));
            window.update_layout();
        }
        self.realized_count()
    }

    /// Alternating 0 / 100 px jitter scrolls.
    pub fn vertical_jitter_scrolls(&self) -> usize {
        let scroll = self.scroll();
        let window = self.window();
        for i in 0..JITTER_SCROLL_OPERATIONS {
            scroll.set_offset(Vector::new(0.0, if (i & 1) == 0 { 100.0 } else { 0.0 }));
            window.update_layout();
        }
        self.realized_count()
    }

    /// Forced stationary re-measure/re-arrange without moving viewport.
    pub fn forced_stationary_layouts(&self) -> usize {
        let repeater = self.repeater();
        let window = self.window();
        for _ in 0..STATIONARY_LAYOUT_OPERATIONS {
            repeater.invalidate_measure();
            window.update_layout();
        }
        self.realized_count()
    }

    /// Insert & remove inside the realized window.
    pub fn collection_insert_remove_burst(&self) -> usize {
        let items = self.items();
        let window = self.window();
        for i in 0..COLLECTION_EDIT_OPERATIONS {
            items.insert(2, format!("Inserted {i}"));
            window.update_layout();
            items.remove_at(2);
            window.update_layout();
        }
        self.realized_count()
    }

    /// Move items inside the realized window.
    pub fn collection_move_burst(&self) -> usize {
        let items = self.items();
        let window = self.window();
        for _ in 0..COLLECTION_MOVE_OPERATIONS {
            items.move_item(2, 12);
            window.update_layout();
            items.move_item(12, 2);
            window.update_layout();
        }
        self.realized_count()
    }

    /// Detach & reattach the scroll host to the window.
    pub fn detach_reattach(&self) -> usize {
        let scroll = self.scroll();
        let window = self.window();
        for _ in 0..DETACH_REATTACH_OPERATIONS {
            window.set_content(None);
            window.update_layout();
            window.set_content(Some(Control::boxed(scroll)));
            window.update_layout();
        }
        self.realized_count()
    }

    /// Switch rapidly between all 4 ControlCatalog layouts on the same 10,000-item repeater.
    pub fn layout_switch(&self) -> usize {
        let repeater = self.repeater();
        let items = self.items();
        let window = self.window();
        let layouts = [
            build_layout(LayoutKind::Stack, items),
            build_layout(LayoutKind::UniformGrid, items),
            build_layout(LayoutKind::Flow, items),
            build_layout(LayoutKind::LinedFlowMetadata, items),
        ];
        for i in 0..LAYOUT_SWITCH_OPERATIONS as usize {
            repeater.set_layout(Some(layouts[i & 3].clone()));
            window.update_layout();
        }
        self.realized_count()
    }
}

impl Drop for VirtualizationBenchmarks {
    fn drop(&mut self) {
        self.cleanup_repeater();
    }
}

#[cfg(feature = "layout-benchmarks")]
pub fn register(registry: &mut Registry) {
    let mut class = registry.class("repeater", "VirtualizationBenchmarks");

    for kind in LayoutKind::ALL {
        let params = format!("Layout={}", kind.label());
        let setup = move || VirtualizationBenchmarks::new(kind);

        class.benchmark(
            "create_and_layout",
            params.clone(),
            setup,
            |b| b.create_and_layout_1k(),
        );
        class
            .benchmark_with_iteration_setup(
                "vertical_small_scrolls",
                params.clone(),
                setup,
                |b| b.setup_default(),
                |b| b.vertical_small_scrolls(),
            )
            .operations_per_invoke(SMALL_SCROLL_OPERATIONS);
        class
            .benchmark_with_iteration_setup(
                "vertical_row_scrolls",
                params.clone(),
                setup,
                |b| b.setup_default(),
                |b| b.vertical_row_scrolls(),
            )
            .operations_per_invoke(ROW_SCROLL_OPERATIONS);
        class
            .benchmark_with_iteration_setup(
                "vertical_fast_jump_scrolls",
                params.clone(),
                setup,
                |b| b.setup_default(),
                |b| b.vertical_fast_jump_scrolls(),
            )
            .operations_per_invoke(FAST_JUMP_OPERATIONS);
        class
            .benchmark_with_iteration_setup(
                "vertical_reverse_scrolls",
                params.clone(),
                setup,
                |b| b.setup_mid_scroll(),
                |b| b.vertical_reverse_scrolls(),
            )
            .operations_per_invoke(REVERSE_SCROLL_OPERATIONS);
        class
            .benchmark_with_iteration_setup(
                "vertical_jitter_scrolls",
                params.clone(),
                setup,
                |b| b.setup_default(),
                |b| b.vertical_jitter_scrolls(),
            )
            .operations_per_invoke(JITTER_SCROLL_OPERATIONS);
        class
            .benchmark_with_iteration_setup(
                "forced_stationary_layouts",
                params.clone(),
                setup,
                |b| b.setup_default(),
                |b| b.forced_stationary_layouts(),
            )
            .operations_per_invoke(STATIONARY_LAYOUT_OPERATIONS);
        class
            .benchmark_with_iteration_setup(
                "collection_insert_remove_burst",
                params.clone(),
                setup,
                |b| b.setup_default(),
                |b| b.collection_insert_remove_burst(),
            )
            .operations_per_invoke(COLLECTION_EDIT_OPERATIONS);
        class
            .benchmark_with_iteration_setup(
                "collection_move_burst",
                params.clone(),
                setup,
                |b| b.setup_default(),
                |b| b.collection_move_burst(),
            )
            .operations_per_invoke(COLLECTION_MOVE_OPERATIONS);
        class
            .benchmark_with_iteration_setup(
                "detach_reattach",
                params,
                setup,
                |b| b.setup_default(),
                |b| b.detach_reattach(),
            )
            .operations_per_invoke(DETACH_REATTACH_OPERATIONS);
    }

    // One cross-layout switching benchmark.
    class
        .benchmark_with_iteration_setup(
            "layout_switch_cycle",
            "",
            || VirtualizationBenchmarks::new(LayoutKind::Stack),
            |b| b.setup_default(),
            |b| b.layout_switch(),
        )
        .operations_per_invoke(LAYOUT_SWITCH_OPERATIONS);
}

#[cfg(test)]
mod tests {
    #[test]
    fn virtualization_benchmarks_smoke() {
        ferroui_benchmarks::harness::smoke_class(super::register, "VirtualizationBenchmarks");
    }
}
