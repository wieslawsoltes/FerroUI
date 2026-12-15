//! Addition of the port (#1909): the Memory page of the developer tools, the labelled memory
//! counters of the application (`MemoryDiagnostics`: the bitmaps, the caches and the GPU textures
//! of the backend) and the visual tree of the inspected top level, refreshed when the page is
//! shown and with its button.

use ferroui_base::diagnostics::MemoryDiagnostics;
use ferroui_base::metadata::into_markup_value;
use ferroui_base::{FerroObject, Ref, Thickness, Visual};
use ferroui_controls::{Button, Control, ScrollViewer, StackPanel, TextBlock};
use std::rc::Rc;

/// The classes of the visual tree the page lists, the most numerous first.
const TOP_CLASSES: usize = 15;

/// The Memory page: a refresh button over the report of the counters.
pub struct MemoryPage {
    view: Ref<Control>,
    text: Ref<TextBlock>,
    root: Ref<FerroObject>,
}

impl MemoryPage {
    /// The page of the developer tools of `root`.
    pub fn new(root: Ref<FerroObject>) -> Rc<Self> {
        MemoryDiagnostics::enable();
        let text = TextBlock::new();
        let refresh = Button::new();
        refresh.set_content(into_markup_value("Refresh".to_string()));
        let panel = StackPanel::new();
        panel.set_spacing(8.0);
        panel.set_margin(Thickness::symmetric(16.0, 12.0));
        panel.children().add(&refresh);
        panel.children().add(&text);
        let scroll = ScrollViewer::new();
        scroll.set_content(Some(Control::boxed(panel)));
        let view: Ref<Control> = scroll.upcast();
        let page = Rc::new(Self { view, text, root });
        let weak = Rc::downgrade(&page);
        let _ = refresh.click(move |_, _| {
            if let Some(page) = weak.upgrade() {
                page.refresh();
            }
        });
        page.refresh();
        page
    }

    /// The view of the page.
    pub fn view(&self) -> Ref<Control> {
        self.view.clone()
    }

    /// Reads the counters again.
    pub fn refresh(&self) {
        self.text.set_text(Some(&Self::report(&self.root)));
    }

    /// The report the page shows: the counters of the application, then the visual tree of
    /// `root` when it is a visual.
    pub fn report(root: &FerroObject) -> String {
        let mut report = MemoryDiagnostics::report();
        if let Some(visual) = root.downcast_ref::<Visual>() {
            report.push_str("Visual tree\n");
            for counter in MemoryDiagnostics::visual_tree_counters(visual, TOP_CLASSES) {
                report.push_str(&format!("  {}: {}\n", counter.name, counter.display_value()));
            }
        }
        report
    }
}
