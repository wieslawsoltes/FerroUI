//! Full `list` scenario (virtualized 10,000 / 1,000,000 order rows) using FerroUI's native
//! `ListBox` + `VirtualizingStackPanel` over an on-demand `IItemsList` (`Vec<u32>`).

use crate::app_ui::{build_order_row_parts, OrderRowParts, Palette};
use crate::spec::*;
use ferroui_base::input::InputElement;
use ferroui_base::layout::{HorizontalAlignment, Layoutable, VerticalAlignment};
use ferroui_base::media::FontWeight;
use ferroui_base::styling::{Selectors, Setter, SetterBase, Style};
use ferroui_base::{BoxedValue, Ref, Thickness};
use ferroui_controls::primitives::{ScrollBarVisibility, TemplatedControl};
use ferroui_controls::templates::{IDataTemplate, IRecyclingDataTemplate, ITemplateWithParam};
use ferroui_controls::{
    box_item, Border, Canvas, Control, Grid, IItemsList, ItemsSource, ListBox, ListBoxItem,
    RowDefinitions, ScrollViewer, TextBlock,
};
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

/// Recycling item template for `ListBox`: constructs 11-control order rows once per realized
/// container slot and rebinds recycled rows in-place during scroll and sort.
struct OrderRowTemplate {
    palette: Rc<Palette>,
    amount_end_x: f64,
    rows: RefCell<HashMap<usize, OrderRowParts>>,
}

impl OrderRowTemplate {
    fn new(palette: Rc<Palette>, amount_end_x: f64) -> Rc<Self> {
        Rc::new(Self { palette, amount_end_x, rows: RefCell::new(HashMap::new()) })
    }

    fn build_new(&self, order_idx: u32) -> Ref<Control> {
        let ord = order(order_idx as usize);
        let parts = build_order_row_parts(&self.palette, &ord, self.amount_end_x);
        let ctrl = parts.root.clone().upcast::<Control>();
        let key = (&*ctrl as *const Control) as usize;
        self.rows.borrow_mut().insert(key, parts);
        ctrl
    }
}

impl ITemplateWithParam<Option<BoxedValue>, Option<Ref<Control>>> for OrderRowTemplate {
    fn build(&self, param: &Option<BoxedValue>) -> Option<Ref<Control>> {
        let &order_idx = param.as_ref()?.downcast_ref::<u32>()?;
        Some(self.build_new(order_idx))
    }
}

impl IDataTemplate for OrderRowTemplate {
    fn as_any(&self) -> Option<&dyn Any> {
        Some(self)
    }

    fn match_(&self, data: Option<&BoxedValue>) -> bool {
        data.is_some_and(|v| v.downcast_ref::<u32>().is_some())
    }

    fn as_recycling_data_template(&self) -> Option<&dyn IRecyclingDataTemplate> {
        Some(self)
    }
}

impl IRecyclingDataTemplate for OrderRowTemplate {
    fn build_with_existing(
        &self,
        data: Option<&BoxedValue>,
        existing: Option<Ref<Control>>,
    ) -> Option<Ref<Control>> {
        let &order_idx = data?.downcast_ref::<u32>()?;
        if let Some(existing) = existing {
            let key = (&*existing as *const Control) as usize;
            if let Some(parts) = self.rows.borrow().get(&key) {
                let ord = order(order_idx as usize);
                parts.bind(&self.palette, &ord);
                return Some(existing);
            }
        }
        Some(self.build_new(order_idx))
    }
}

/// On-demand virtualized list over `Vec<u32>` order indices (4 MB for 1,000,000 rows).
struct VirtualOrdersList {
    indices: Vec<u32>,
}

impl VirtualOrdersList {
    fn new(count: usize, sorted: bool) -> Rc<Self> {
        Rc::new(Self { indices: list_order(count, sorted) })
    }
}

impl IItemsList for VirtualOrdersList {
    fn count(&self) -> usize {
        self.indices.len()
    }

    fn get_at(&self, index: usize) -> Option<BoxedValue> {
        box_item(&self.indices[index])
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// Handle to a constructed `list` scenario root control.
pub struct ListDashboard {
    pub root: Ref<Control>,
    pub list_box: Ref<ListBox>,
}

impl ListDashboard {
    pub fn build(count: usize) -> Self {
        let p = Palette::new();
        let sorted = Rc::new(Cell::new(false));

        let root = Grid::new();
        root.set_background(Some(p.card_bg.clone()));
        root.set_row_definitions(RowDefinitions::parse("44,*").unwrap());

        // Full-width header (44px, TABLE_HEADER_BG, 1px bottom RULE, no radius/shadow).
        let header = Border::new();
        header.set_height(TABLE_HEADER_HEIGHT);
        header.set_background(Some(p.table_header_bg.clone()));
        header.set_border_brush(Some(p.rule.clone()));
        header.set_border_thickness(Thickness::new(0.0, 0.0, 0.0, 1.0));

        let hcanvas = Canvas::new();
        let col_xs = [COL_ORDER, COL_CUSTOMER, COL_STATUS, COL_PROGRESS];
        for (idx, &x) in col_xs.iter().enumerate() {
            let lbl = TextBlock::new();
            lbl.set_text(Some(COLUMNS[idx]));
            lbl.set_font_size(12.0);
            lbl.set_font_weight(FontWeight::SemiBold);
            lbl.set_foreground(Some(p.muted.clone()));
            lbl.set_height(TABLE_HEADER_HEIGHT - 1.0);
            lbl.set_vertical_alignment(VerticalAlignment::Center);
            Canvas::set_left(&lbl, x);
            Canvas::set_top(&lbl, 0.0);
            hcanvas.children().add(lbl.upcast::<Control>());
        }

        // Sortable AMOUNT title ending 24px from right edge of 1280px window (1136..1256).
        let amount_end = WINDOW_WIDTH - 24.0;
        let sort_box = Border::new();
        sort_box.set_width(SORT_WIDTH);
        sort_box.set_height(TABLE_HEADER_HEIGHT - 1.0);
        sort_box.set_background(Some(p.transparent.clone()));
        let sort_lbl = TextBlock::new();
        sort_lbl.set_text(Some(COLUMNS[SORT_COLUMN]));
        sort_lbl.set_font_size(12.0);
        sort_lbl.set_font_weight(FontWeight::SemiBold);
        sort_lbl.set_foreground(Some(p.muted.clone()));
        sort_lbl.set_horizontal_alignment(HorizontalAlignment::Right);
        sort_lbl.set_vertical_alignment(VerticalAlignment::Center);
        sort_box.set_child(Some(sort_lbl.clone().upcast::<Control>()));
        Canvas::set_left(&sort_box, amount_end - SORT_WIDTH);
        Canvas::set_top(&sort_box, 0.0);
        hcanvas.children().add(sort_box.clone().upcast::<Control>());
        header.set_child(Some(hcanvas.upcast::<Control>()));
        Grid::set_row(&header, 0);
        root.children().add(header.upcast::<Control>());

        // Virtualized ListBox with zero padding/border so row 0 starts cleanly at y = 44.
        let list_box = ListBox::new();
        list_box.set_background(Some(p.card_bg.clone()));
        list_box.set_border_thickness(Thickness::uniform(0.0));
        list_box.set_padding(Thickness::uniform(0.0));
        // Strip default theme padding/margin on ListBoxItem so each row is exactly 52px tall.
        let item_style = Style::new();
        item_style.set_selector(Some(Selectors::of_type::<ListBoxItem>()));
        item_style.setters().add(Setter::new(
            TemplatedControl::padding_property(),
            Thickness::uniform(0.0),
        ) as Rc<dyn SetterBase>);
        item_style.setters().add(Setter::new(
            Layoutable::margin_property(),
            Thickness::uniform(0.0),
        ) as Rc<dyn SetterBase>);
        item_style.setters().add(Setter::new(
            Layoutable::min_height_property(),
            0.0_f64,
        ) as Rc<dyn SetterBase>);
        list_box.styles().add(item_style);
        list_box.set_value(ScrollViewer::horizontal_scroll_bar_visibility_property(), ScrollBarVisibility::Disabled);
        list_box.set_value(ScrollViewer::vertical_scroll_bar_visibility_property(), ScrollBarVisibility::Auto);

        // Recycling item template building and rebinding exact 52px order rows in-place.
        let template: Rc<dyn IDataTemplate> = OrderRowTemplate::new(p.clone(), amount_end - 16.0);
        list_box.set_item_template(Some(template));
        list_box.set_items_source(Some(ItemsSource::new(VirtualOrdersList::new(count, false))));

        // Click on AMOUNT header sorts the virtual list indices and updates the source.
        {
            let lb = list_box.clone();
            let sorted_ref = sorted.clone();
            let lbl_ref = sort_lbl.clone();
            let primary = p.primary.clone();
            let muted = p.muted.clone();
            sort_box.add_handler(
                InputElement::pointer_pressed_event(),
                move |_, e| {
                    e.set_handled(true);
                    let next = !sorted_ref.get();
                    sorted_ref.set(next);
                    lbl_ref.set_foreground(Some(if next { primary.clone() } else { muted.clone() }));
                    lb.set_items_source(Some(ItemsSource::new(VirtualOrdersList::new(count, next))));
                },
            );
        }

        Grid::set_row(&list_box, 1);
        root.children().add(list_box.clone().upcast::<Control>());

        Self { root: root.upcast::<Control>(), list_box }
    }
}
