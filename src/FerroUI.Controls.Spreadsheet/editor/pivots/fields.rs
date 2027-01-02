//! The list of the fields of a pivot table beside the cells, and the areas that they are dragged to.

use super::super::menus::Entry;
use super::super::SpreadsheetEditor;
use super::ActivePivot;
use crate::forms::{button, check_box, is_on, label, text_of};
use ferroui_base::input::{
    InputElement, InputElementImpl, InputElementImplExt, Key, KeyEventArgs, PointerCaptureLostEventArgs, PointerEventArgs,
    PointerPressedEventArgs, PointerReleasedEventArgs,
};
use ferroui_base::interactivity::{Interactive, InteractiveImpl, RoutingStrategies};
use ferroui_base::layout::{HorizontalAlignment, LayoutableImpl, Orientation, VerticalAlignment};
use ferroui_base::media::{FontWeight, TextTrimming};
use ferroui_base::{
    ferro_class, ferro_impl_classes, instantiate, FerroObjectImpl, IntoRef, Point, Rect, Ref, StyledElementImpl, Thickness,
    VisualImpl, WeakRef,
};
use ferroui_controls::automation::AutomationProperties;
use ferroui_controls::{
    Border, Button, Canvas, CheckBox, ColumnDefinitions, Control, ControlImpl, Decorator, Dock, DockPanel, Grid, Panel,
    RowDefinitions, ScrollViewer, StackPanel, TextBlock, TextBox, ToolTip,
};
use ferroui_controls_office::OfficeIcon;
use ferroui_spreadsheet_core::edit::Result;
use ferroui_spreadsheet_core::pivot::{AxisField, PivotCache, PivotTable, PivotValue};
use ferroui_spreadsheet_core::EditError;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;

/// The most fields that the list shows; the search finds the others.
const MOST: usize = 500;
const WIDTH: f64 = 280.0;
/// How far the pointer moves before a press becomes a drag.
const DRAG_DISTANCE: f64 = 4.0;
const ACCENT: u32 = 0xFF10_7C41;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Area {
    Filters,
    Columns,
    Rows,
    Values,
}

const AREAS: [(Area, &str, &str); 4] = [
    (Area::Filters, "Filters", "Filter"),
    (Area::Columns, "Columns", "TextColumns"),
    (Area::Rows, "Rows", "DistributeRows"),
    (Area::Values, "Values", "AutoSum"),
];

/// The names of the areas for the chart of a pivot table.
const CHART_AREAS: [&str; 4] = ["Filters", "Legend (Series)", "Axis (Categories)", "Values"];

/// Something that can be dragged.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Item {
    /// A field of the list.
    Field(u32),
    /// A field in an area, or the values as a whole.
    Axis(Area, AxisField),
    Value(usize),
}

struct Dragged {
    item: Item,
    start: Point,
    is_moved: bool,
    /// The area and the place in it that the item goes to.
    target: Option<(Area, usize)>,
}

/// The pivot table that is shown.
#[derive(Clone)]
struct Shown {
    pivot: ActivePivot,
    search: String,
    /// With deferred changes, the table as it will be.
    draft: PivotTable,
}

/// The fields of a pivot table: which of them it has, and in which areas.
#[repr(C)]
pub struct PivotFieldList {
    base: Decorator,
    editor: RefCell<Option<WeakRef<SpreadsheetEditor>>>,
    search: Ref<TextBox>,
    fields: Ref<StackPanel>,
    areas: [(Ref<Border>, Ref<StackPanel>); 4],
    /// The title of the list, and those of the areas.
    title: Ref<TextBlock>,
    names: [Ref<TextBlock>; 4],
    defers: Ref<CheckBox>,
    update: Ref<Button>,
    /// The name of what is dragged, and the line where it goes.
    ghost: Ref<Border>,
    line: Ref<Border>,
    shown: RefCell<Option<Shown>>,
    items: RefCell<Vec<(Item, WeakRef<Control>)>>,
    drag: RefCell<Option<Dragged>>,
    /// The list takes the pointer from the button that was pressed.
    is_taking: Cell<bool>,
    is_sorted: Cell<bool>,
}

ferro_class!(PivotFieldList: Decorator);
ferroui_base::ferro_class_info!(PivotFieldList { new: PivotFieldList::new });
ferro_impl_classes!(PivotFieldList: StyledElementImpl, InteractiveImpl, ControlImpl, LayoutableImpl, FerroObjectImpl);
ferro_impl_classes!(PivotFieldList: VisualImpl);

impl InputElementImpl for PivotFieldList {
    fn on_key_down(this: &Self, e: &KeyEventArgs) {
        if e.key == Key::Escape {
            if this.drag.take().is_some() {
                this.hide_marks();
            } else if let Some(editor) = this.editor() {
                editor.focus_cells();
            }
            e.set_handled(true);
            return;
        }
        Self::parent_on_key_down(this, e);
    }

    fn on_pointer_capture_lost(this: &Self, e: &PointerCaptureLostEventArgs) {
        Self::parent_on_pointer_capture_lost(this, e);
        // The button that was pressed loses it to the list when a drag begins.
        if this.drag.borrow().as_ref().is_some_and(|drag| drag.is_moved) && !this.is_taking.get() {
            this.drag.take();
            this.hide_marks();
        }
    }
}

fn heading(text: &str) -> Ref<TextBlock> {
    let heading = label(text);
    heading.set_margin(Thickness::new(0.0, 4.0, 0.0, 2.0));
    heading
}

/// A small button without a frame.
fn tool(icon: &str, name: &str, run: impl Fn() + 'static) -> Ref<Button> {
    let button = button("", run);
    if let Some(icon) = OfficeIcon::of(icon) {
        button.set_content(Some(Rc::new(icon.into_ref() as Ref<Control>)));
    }
    button.set_background(Some(crate::util::brush(0)));
    button.set_padding(Thickness::uniform(5.0));
    ToolTip::set_tip(&button, Some(Rc::new(name.to_owned())));
    AutomationProperties::set_name(&button, Some(name));
    button
}

fn scrolled(panel: &Ref<StackPanel>) -> Ref<ScrollViewer> {
    let viewer = ScrollViewer::new();
    viewer.set_content(Some(Rc::new(panel.clone().into_ref() as Ref<Control>)));
    viewer
}

/// Puts a control into a cell of a grid.
fn put(grid: &Grid, control: impl IntoRef<Control>, row: i32, column: i32) {
    let control = control.into_ref();
    Grid::set_row(&control, row);
    Grid::set_column(&control, column);
    grid.children().add(control);
}

/// Whether a field goes to the values when it is checked.
fn is_numeric(cache: &PivotCache, field: u32) -> bool {
    let source = &cache.fields[field as usize];
    source.formula.is_some()
        || source.group.is_none()
            && !source.values.is_empty()
            && source.values.iter().all(|value| matches!(value, PivotValue::Number(_)))
}

fn is_used(table: &PivotTable, field: u32) -> bool {
    table.is_on_axis(field) || table.values.iter().any(|value| value.field == field)
}

fn is_filtered(table: &PivotTable, field: u32) -> bool {
    table.filters.iter().any(|filter| filter.field == field)
        || table.pages.iter().any(|page| page.field == field && page.item.is_some())
        || table.fields.get(field as usize).is_some_and(|field| field.has_hidden_items())
}

/// Takes what is in an area out of it.
fn take_out(table: &mut PivotTable, item: Item) {
    match item {
        Item::Field(field) | Item::Axis(_, AxisField::Field(field)) => table.remove_from_axis(field),
        Item::Axis(_, AxisField::Values) => (0..table.values.len()).rev().for_each(|value| table.remove_value(value)),
        Item::Value(value) => table.remove_value(value),
    }
}

/// Puts an item into an area.
fn drop_item(table: &mut PivotTable, cache: &PivotCache, item: Item, area: Area, place: usize) -> Result {
    let field = match item {
        Item::Field(field) | Item::Axis(_, AxisField::Field(field)) => field,
        Item::Axis(_, AxisField::Values) => {
            if matches!(area, Area::Rows | Area::Columns) {
                table.add_to_axis(cache, AxisField::Values, area == Area::Rows, place);
                return Ok(());
            }
            return Err(EditError::Invalid("The field that you are moving cannot be placed in that area of the report."));
        }
        Item::Value(value) if area == Area::Values => {
            table.move_value(value, place);
            return Ok(());
        }
        Item::Value(value) => table.values.get(value).map_or(0, |value| value.field),
    };
    if area != Area::Values && cache.fields[field as usize].formula.is_some() {
        return Err(EditError::Invalid("A calculated field can only be in the area of values."));
    }
    if let Item::Value(value) = item {
        table.remove_value(value);
    }
    match area {
        Area::Filters => table.add_to_pages(cache, field, place),
        Area::Rows | Area::Columns => table.add_to_axis(cache, AxisField::Field(field), area == Area::Rows, place),
        Area::Values => {
            if matches!(item, Item::Axis(..)) {
                table.remove_from_axis(field);
            }
            table.add_value(cache, field, place);
        }
    }
    Ok(())
}

impl PivotFieldList {
    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self {
            base: Decorator::construct(),
            editor: RefCell::default(),
            search: TextBox::new(),
            fields: StackPanel::new(),
            areas: std::array::from_fn(|_| (Border::new(), StackPanel::new())),
            title: label(""),
            names: std::array::from_fn(|_| label("")),
            defers: check_box("Defer Layout Update", false),
            update: Button::new(),
            ghost: Border::new(),
            line: Border::new(),
            shown: RefCell::default(),
            items: RefCell::default(),
            drag: RefCell::default(),
            is_taking: Cell::new(false),
            is_sorted: Cell::new(false),
        }
    }

    pub fn new() -> Ref<Self> {
        let this = instantiate!(Self::construct());
        let run = |run: fn(&Self)| {
            let weak = this.downgrade();
            move || {
                if let Some(this) = weak.upgrade() {
                    run(&this);
                }
            }
        };
        let title = DockPanel::new();
        let text = this.title.clone();
        text.set_font_size(16.0);
        text.set_font_weight(FontWeight::SemiBold);
        text.set_vertical_alignment(VerticalAlignment::Center);
        let close = tool(
            "Close",
            "Close",
            run(|this| {
                if let Some(editor) = this.editor() {
                    editor.set_shows_pivot_fields(false);
                    editor.focus_cells();
                }
            }),
        );
        let order = tool("Settings", "Tools", run(Self::show_tools));
        for button in [&close, &order] {
            DockPanel::set_dock(button, Dock::Right);
            title.children().add(button.clone());
        }
        title.children().add(text);

        this.search.set_placeholder_text(Some("Search"));
        this.search.set_margin(Thickness::new(0.0, 2.0, 0.0, 4.0));
        AutomationProperties::set_name(&this.search, Some("Search fields"));
        let weak = this.downgrade();
        this.search.text_changed(move |_, _| {
            if let Some(this) = weak.upgrade() {
                this.show_again();
            }
        });

        let areas = Grid::new();
        areas.set_column_definitions(ColumnDefinitions::parse("*,8,*").unwrap_or_default());
        areas.set_row_definitions(RowDefinitions::parse("Auto,*,Auto,*").unwrap_or_default());
        for (index, (.., icon)) in (0i32..).zip(AREAS) {
            let (row, column) = (index / 2 * 2, index % 2 * 2);
            let title = StackPanel::new();
            title.set_orientation(Orientation::Horizontal);
            title.set_spacing(6.0);
            title.set_margin(Thickness::new(0.0, 6.0, 0.0, 3.0));
            if let Some(icon) = OfficeIcon::of(icon) {
                title.children().add(icon);
            }
            let text = &this.names[index as usize];
            title.children().add(text.clone());
            put(&areas, title, row, column);
            let (frame, panel) = &this.areas[index as usize];
            frame.set_border_thickness(Thickness::uniform(1.0));
            frame.set_border_brush(Some(crate::util::brush(0x6080_8080)));
            // A part without color gets no pointer.
            frame.set_background(Some(crate::util::brush(0x0080_8080)));
            frame.set_child(Some(scrolled(panel).into_ref()));
            panel.set_margin(Thickness::uniform(2.0));
            panel.set_spacing(2.0);
            put(&areas, frame.clone(), row + 1, column);
        }

        let below = DockPanel::new();
        below.set_margin(Thickness::new(0.0, 8.0, 0.0, 0.0));
        this.update.set_content(Some(Rc::new("Update".to_owned())));
        this.update.set_is_enabled(false);
        DockPanel::set_dock(&this.update, Dock::Right);
        let commit = run(Self::commit);
        this.update.click(move |_, _| commit());
        let weak = this.downgrade();
        this.defers.is_checked_changed(move |_, _| {
            if let Some(this) = weak.upgrade().filter(|this| !is_on(&this.defers)) {
                this.commit();
            }
        });
        below.children().add(this.update.clone());
        below.children().add(this.defers.clone());

        let list = Border::new();
        list.set_border_thickness(Thickness::new(0.0, 0.0, 0.0, 1.0));
        list.set_border_brush(Some(crate::util::brush(0x6080_8080)));
        list.set_child(Some(scrolled(&this.fields).into_ref()));

        let body = Grid::new();
        body.set_margin(Thickness::uniform(10.0));
        body.set_row_definitions(RowDefinitions::parse("Auto,Auto,Auto,*,Auto,*,Auto").unwrap_or_default());
        put(&body, title, 0, 0);
        put(&body, heading("Choose fields to add to report:"), 1, 0);
        put(&body, this.search.clone(), 2, 0);
        put(&body, list, 3, 0);
        put(&body, heading("Drag fields between areas below:"), 4, 0);
        put(&body, areas, 5, 0);
        put(&body, below, 6, 0);

        this.ghost.set_background(Some(crate::util::brush(0xE0FF_FFFF)));
        this.ghost.set_border_brush(Some(crate::util::brush(ACCENT)));
        this.ghost.set_border_thickness(Thickness::uniform(1.0));
        this.ghost.set_padding(Thickness::symmetric(6.0, 3.0));
        this.line.set_background(Some(crate::util::brush(ACCENT)));
        this.line.set_height(2.0);
        let marks = Canvas::new();
        marks.set_is_hit_test_visible(false);
        for mark in [&this.ghost, &this.line] {
            mark.set_is_visible(false);
            marks.children().add(mark.clone());
        }
        let whole = Panel::new();
        whole.set_width(WIDTH);
        whole.children().add(body);
        whole.children().add(marks);
        this.set_child(Some(whole.into_ref()));
        this.listen();
        this
    }

    /// Takes the pointer before the buttons do, so that what is pressed can be dragged.
    fn listen(&self) {
        let weak = self.to_ref().downgrade();
        let pressed = move |_: &Interactive, e: &PointerPressedEventArgs| {
            if let Some(this) = weak.upgrade() {
                this.pressed(e);
            }
        };
        self.add_handler_with(InputElement::pointer_pressed_event(), pressed, RoutingStrategies::TUNNEL, true);
        let weak = self.to_ref().downgrade();
        let moved = move |_: &Interactive, e: &PointerEventArgs| {
            if let Some(this) = weak.upgrade() {
                this.moved(e);
            }
        };
        self.add_handler_with(InputElement::pointer_moved_event(), moved, RoutingStrategies::TUNNEL, true);
        let weak = self.to_ref().downgrade();
        let released = move |_: &Interactive, e: &PointerReleasedEventArgs| {
            if let Some(this) = weak.upgrade() {
                this.released(e);
            }
        };
        self.add_handler_with(InputElement::pointer_released_event(), released, RoutingStrategies::TUNNEL, true);
    }

    pub(in crate::editor) fn set_editor(&self, editor: &Ref<SpreadsheetEditor>) {
        *self.editor.borrow_mut() = Some(editor.downgrade());
    }

    fn editor(&self) -> Option<Ref<SpreadsheetEditor>> {
        self.editor.borrow().as_ref()?.upgrade()
    }

    // What is shown

    /// Shows the fields of a pivot table, if it is another one than before.
    pub(super) fn show(&self, pivot: &ActivePivot) {
        let is_same = self.shown.borrow().as_ref().is_some_and(|shown| {
            let known = &shown.pivot;
            known.sheet == pivot.sheet
                && known.is_of_chart == pivot.is_of_chart
                && Arc::ptr_eq(&known.cache, &pivot.cache)
                && (Arc::ptr_eq(&known.tables, &pivot.tables) && known.place == pivot.place || known.table() == pivot.table())
        });
        if is_same {
            return;
        }
        let draft = pivot.table().clone();
        self.title.set_text(Some(if pivot.is_of_chart { "PivotChart Fields" } else { "PivotTable Fields" }));
        for (index, text) in self.names.iter().enumerate() {
            let name = if pivot.is_of_chart { CHART_AREAS[index] } else { AREAS[index].1 };
            text.set_text(Some(name));
            AutomationProperties::set_name(&self.areas[index].1, Some(name));
        }
        *self.shown.borrow_mut() = Some(Shown { pivot: pivot.clone(), search: String::new(), draft });
        self.update.set_is_enabled(false);
        self.show_again();
    }

    /// Makes all items again, for a search and after a change.
    fn show_again(&self) {
        let Some(mut shown) = self.shown.borrow().clone() else { return };
        shown.search = text_of(&self.search).trim().to_lowercase();
        self.items.borrow_mut().clear();
        self.show_fields(&shown);
        let (table, cache) = (&shown.draft, &shown.pivot.cache);
        let name = |field: &AxisField| match field {
            AxisField::Field(field) => table.field_name(cache, *field).clone(),
            AxisField::Values => "Values".into(),
        };
        let axis = |area: Area, axis: &[AxisField]| -> Vec<(Item, Arc<str>)> {
            axis.iter().map(|field| (Item::Axis(area, *field), name(field))).collect()
        };
        let pages: Vec<AxisField> = table.pages.iter().map(|page| AxisField::Field(page.field)).collect();
        let values = table.values.iter().enumerate().map(|(at, value)| (Item::Value(at), value.name.clone())).collect();
        let lists = [axis(Area::Filters, &pages), axis(Area::Columns, &table.columns), axis(Area::Rows, &table.rows), values];
        for ((_, panel), items) in self.areas.iter().zip(lists) {
            panel.children().clear();
            for (item, name) in items {
                let chip = self.chip(item, &name);
                self.items.borrow_mut().push((item, chip.clone().upcast::<Control>().downgrade()));
                panel.children().add(chip);
            }
        }
        *self.shown.borrow_mut() = Some(shown);
    }

    fn show_fields(&self, shown: &Shown) {
        let (table, cache) = (&shown.draft, &shown.pivot.cache);
        self.fields.children().clear();
        let mut fields: Vec<u32> = (0..cache.fields.len() as u32).collect();
        if self.is_sorted.get() {
            fields.sort_by_key(|field| table.field_name(cache, *field).to_lowercase());
        }
        let is_found =
            |field: &u32| shown.search.is_empty() || table.field_name(cache, *field).to_lowercase().contains(&shown.search);
        let found: Vec<u32> = fields.into_iter().filter(is_found).collect();
        for field in found.iter().take(MOST).copied() {
            let name = table.field_name(cache, field).clone();
            let row = DockPanel::new();
            if is_filtered(table, field) {
                if let Some(icon) = OfficeIcon::of("Filter") {
                    icon.set_width(14.0);
                    icon.set_height(14.0);
                    DockPanel::set_dock(&icon, Dock::Right);
                    ToolTip::set_tip(&icon, Some(Rc::new("The field is filtered".to_owned())));
                    row.children().add(icon);
                }
            }
            let check = check_box(&name, is_used(table, field));
            check.set_min_height(26.0);
            check.set_horizontal_alignment(HorizontalAlignment::Stretch);
            if is_used(table, field) {
                check.set_font_weight(FontWeight::SemiBold);
            }
            let weak = self.to_ref().downgrade();
            check.click(move |_, _| {
                if let Some(this) = weak.upgrade() {
                    this.check(field);
                }
            });
            row.children().add(check);
            self.items.borrow_mut().push((Item::Field(field), row.clone().upcast::<Control>().downgrade()));
            self.fields.children().add(row);
        }
        if found.len() > MOST {
            self.fields.children().add(label("Search to find more fields."));
        }
    }

    /// The button of a field in an area.
    fn chip(&self, item: Item, name: &str) -> Ref<Button> {
        let chip = Button::new();
        let content = DockPanel::new();
        let arrow = label("▾");
        DockPanel::set_dock(&arrow, Dock::Right);
        content.children().add(arrow);
        let text = TextBlock::new();
        text.set_text(Some(name));
        text.set_text_trimming(<dyn TextTrimming>::character_ellipsis());
        content.children().add(text);
        chip.set_content(Some(Rc::new(content.into_ref() as Ref<Control>)));
        chip.set_horizontal_alignment(HorizontalAlignment::Stretch);
        chip.set_horizontal_content_alignment(HorizontalAlignment::Stretch);
        chip.set_padding(Thickness::symmetric(6.0, 2.0));
        chip.set_min_height(24.0);
        ToolTip::set_tip(&chip, Some(Rc::new(name.to_owned())));
        AutomationProperties::set_name(&chip, Some(name));
        let (weak, own) = (self.to_ref().downgrade(), chip.downgrade());
        chip.click(move |_, _| {
            if let (Some(this), Some(chip)) = (weak.upgrade(), own.upgrade()) {
                this.show_menu(item, &chip.upcast());
            }
        });
        chip
    }

    // Changes

    /// Changes the pivot table, or what it will be after the update.
    fn change(&self, change: impl Fn(&mut PivotTable, &PivotCache) -> Result + 'static) {
        if is_on(&self.defers) {
            let result = match self.shown.borrow_mut().as_mut() {
                Some(shown) => {
                    let (before, cache) = (shown.draft.clone(), Arc::clone(&shown.pivot.cache));
                    let result = change(&mut shown.draft, &cache);
                    if result.is_err() {
                        shown.draft = before;
                    }
                    result
                }
                None => return,
            };
            match (result, self.editor().and_then(|editor| editor.session())) {
                (Ok(()), _) => self.update.set_is_enabled(true),
                (Err(error), Some(session)) => session.report(&error),
                _ => {}
            }
            self.show_again();
            return;
        }
        if let Some(editor) = self.editor() {
            if !editor.change_pivot("Change Fields", change) {
                // A check that nothing came of goes back.
                self.show_again();
            }
        }
    }

    /// Makes the changes that were put off.
    fn commit(&self) {
        let Some(draft) =
            self.shown.borrow().as_ref().filter(|shown| shown.draft != *shown.pivot.table()).map(|shown| shown.draft.clone())
        else {
            return;
        };
        self.update.set_is_enabled(false);
        if let Some(editor) = self.editor() {
            editor.change_pivot("Change Fields", move |table, _| {
                let new = draft.clone();
                (table.fields, table.filters, table.values) = (new.fields, new.filters, new.values);
                (table.rows, table.columns, table.pages) = (new.rows, new.columns, new.pages);
                Ok(())
            });
        }
    }

    /// Adds a field to the table where it usually goes, or takes it away.
    pub(in crate::editor) fn check(&self, field: u32) {
        self.change(move |table, cache| {
            if is_used(table, field) {
                table.remove_from_axis(field);
                for value in (0..table.values.len()).rev() {
                    if table.values[value].field == field {
                        table.remove_value(value);
                    }
                }
            } else if is_numeric(cache, field) {
                table.add_value(cache, field, usize::MAX);
            } else {
                let place = table.rows.iter().position(|known| *known == AxisField::Values).unwrap_or(usize::MAX);
                table.add_to_axis(cache, AxisField::Field(field), true, place);
            }
            Ok(())
        });
    }

    fn put(&self, item: Item, target: Option<(Area, usize)>) {
        self.change(move |table, cache| match target {
            Some((area, place)) => drop_item(table, cache, item, area, place),
            None => {
                take_out(table, item);
                Ok(())
            }
        });
    }

    // Menus

    fn show_tools(&self) {
        let Some(editor) = self.editor() else { return };
        let order = |name: &str, is_sorted: bool| {
            let weak = self.to_ref().downgrade();
            Entry::other(name.to_owned(), self.is_sorted.get() == is_sorted, move |_: &SpreadsheetEditor| {
                if let Some(this) = weak.upgrade() {
                    this.is_sorted.set(is_sorted);
                    this.show_again();
                }
            })
        };
        let entries = vec![order("Sort A to Z", true), order("Sort in Data Source Order", false)];
        editor.show_menu(entries, &self.search.clone().upcast());
    }

    fn show_menu(&self, item: Item, target: &Ref<Control>) {
        let Some(editor) = self.editor() else { return };
        editor.show_menu(self.menu(item), target);
    }

    fn menu(&self, item: Item) -> Vec<Entry> {
        let Some(shown) = self.shown.borrow().clone() else { return Vec::new() };
        let (table, cache) = (&shown.draft, &shown.pivot.cache);
        let entry = |name: &str, target: Option<(Area, usize)>| {
            let weak = self.to_ref().downgrade();
            Entry::other(name.to_owned(), false, move |_: &SpreadsheetEditor| {
                if let Some(this) = weak.upgrade() {
                    this.put(item, target);
                }
            })
        };
        let mut entries = Vec::new();
        let own = match item {
            Item::Field(_) => None,
            Item::Axis(area, field) => {
                let fields: Vec<AxisField> = match area {
                    Area::Filters => table.pages.iter().map(|page| AxisField::Field(page.field)).collect(),
                    Area::Columns => table.columns.clone(),
                    Area::Rows | Area::Values => table.rows.clone(),
                };
                Some((area, fields.iter().position(|known| *known == field).unwrap_or(0), fields.len()))
            }
            Item::Value(at) => Some((Area::Values, at, table.values.len())),
        };
        if let Some((area, at, count)) = own.filter(|(.., count)| *count > 1) {
            if at > 0 {
                entries.push(entry("Move Up", Some((area, at - 1))));
            }
            if at + 1 < count {
                entries.push(entry("Move Down", Some((area, at + 1))));
            }
            if at > 0 {
                entries.push(entry("Move to Beginning", Some((area, 0))));
            }
            if at + 1 < count {
                entries.push(entry("Move to End", Some((area, count - 1))));
            }
            entries.push(Entry::Line);
        }
        let field = match item {
            Item::Field(field) | Item::Axis(_, AxisField::Field(field)) => Some(field),
            Item::Value(value) => table.values.get(value).map(|value| value.field),
            Item::Axis(_, AxisField::Values) => None,
        };
        let is_calculated = field.is_some_and(|field| cache.fields[field as usize].formula.is_some());
        let verb = if own.is_some() { "Move" } else { "Add" };
        for (area, name) in [
            (Area::Filters, "to Report Filter"),
            (Area::Rows, "to Row Labels"),
            (Area::Columns, "to Column Labels"),
            (Area::Values, "to Values"),
        ] {
            let is_possible = match area {
                Area::Rows | Area::Columns => !is_calculated,
                Area::Filters => field.is_some() && !is_calculated,
                Area::Values => field.is_some(),
            };
            if is_possible && own.is_none_or(|(known, ..)| known != area) {
                entries.push(entry(&format!("{verb} {name}"), Some((area, usize::MAX))));
            }
        }
        if let (Item::Field(field), false) = (item, is_calculated) {
            entries.push(Entry::Line);
            let add = move |editor: &SpreadsheetEditor| editor.add_as_slicer(field);
            entries.push(Entry::other("Add as Slicer".to_owned(), false, add));
        }
        let is_removable = own.is_some() || field.is_some_and(|field| table.is_on_axis(field));
        if is_removable {
            entries.extend([Entry::Line, entry("Remove Field", None)]);
        }
        match item {
            Item::Axis(_, AxisField::Field(field)) => {
                entries.push(Entry::Line);
                entries.push(Entry::other("Field Settings…".to_owned(), false, move |editor: &SpreadsheetEditor| {
                    editor.show_field_settings(field)
                }));
            }
            Item::Value(value) => {
                entries.push(Entry::Line);
                entries.push(Entry::other("Value Field Settings…".to_owned(), false, move |editor: &SpreadsheetEditor| {
                    editor.show_value_settings(value as u32, 0)
                }));
            }
            _ => {}
        }
        entries
    }

    // Dragging

    fn place_of(&self, control: &Control) -> Option<Rect> {
        let origin = control.translate_point(Point::default(), self)?;
        Some(Rect::from_position_size(origin, control.bounds().size()))
    }

    fn item_at(&self, at: Point) -> Option<(Item, Ref<Control>)> {
        let items = self.items.borrow();
        let found = items.iter().find_map(|(item, control)| {
            let control = control.upgrade()?;
            self.place_of(&control)?.contains(at).then_some((*item, control))
        })?;
        // What is scrolled away is behind something else.
        let is_field = matches!(found.0, Item::Field(_));
        let frame = match is_field {
            true => self.fields.parent().and_then(|parent| parent.cast::<Control>()),
            false => self
                .areas
                .iter()
                .map(|(frame, _)| frame.clone().upcast::<Control>())
                .find(|frame| self.place_of(frame).is_some_and(|place| place.contains(at))),
        };
        let frame = frame?;
        self.place_of(&frame)?.contains(at).then_some(found)
    }

    /// The area at a point, and the place among its items.
    fn target_at(&self, at: Point) -> Option<(Area, usize)> {
        let index = self.areas.iter().position(|(frame, _)| self.place_of(frame).is_some_and(|place| place.contains(at)))?;
        let chips = self.chips(index);
        let place = chips.iter().take_while(|chip| at.y > chip.y + chip.height / 2.0).count();
        Some((AREAS[index].0, place))
    }

    fn chips(&self, area: usize) -> Vec<Rect> {
        self.areas[area].1.children().snapshot().iter().filter_map(|chip| self.place_of(chip)).collect()
    }

    fn pressed(&self, e: &PointerPressedEventArgs) {
        let point = e.get_current_point(Some(self));
        let Some((item, control)) = self.item_at(point.position) else { return };
        if point.properties.is_right_button_pressed {
            self.show_menu(item, &control);
            e.set_handled(true);
        } else if point.properties.is_left_button_pressed {
            *self.drag.borrow_mut() = Some(Dragged { item, start: point.position, is_moved: false, target: None });
        }
    }

    fn moved(&self, e: &PointerEventArgs) {
        let at = e.get_position(Some(self));
        let begins = match self.drag.borrow_mut().as_mut() {
            Some(drag) => {
                let begins = !drag.is_moved && Point::distance(at, drag.start) >= DRAG_DISTANCE;
                drag.is_moved |= begins;
                if !drag.is_moved {
                    return;
                }
                begins
            }
            None => return,
        };
        if begins {
            self.is_taking.set(true);
            e.pointer().capture(Some(&self.to_ref().upcast()));
            self.is_taking.set(false);
            self.show_ghost();
        }
        self.drag_to(at);
        e.set_handled(true);
    }

    fn show_ghost(&self) {
        let name = {
            let (shown, drag) = (self.shown.borrow(), self.drag.borrow());
            let (Some(shown), Some(drag)) = (shown.as_ref(), drag.as_ref()) else { return };
            match drag.item {
                Item::Field(field) | Item::Axis(_, AxisField::Field(field)) => {
                    shown.draft.field_name(&shown.pivot.cache, field).to_string()
                }
                Item::Axis(_, AxisField::Values) => "Values".to_owned(),
                Item::Value(value) => shown.draft.values.get(value).map_or_else(String::new, |value| value.name.to_string()),
            }
        };
        let text = label(&name);
        text.set_foreground(Some(crate::util::brush(0xFF20_2020)));
        self.ghost.set_child(Some(text.into_ref()));
        self.ghost.set_is_visible(true);
    }

    fn drag_to(&self, at: Point) {
        let target = self.target_at(at);
        if let Some(drag) = self.drag.borrow_mut().as_mut() {
            drag.target = target;
        }
        Canvas::set_left(&self.ghost, at.x + 10.0);
        Canvas::set_top(&self.ghost, at.y + 6.0);
        let Some((area, place)) = target else {
            self.line.set_is_visible(false);
            return;
        };
        let index = AREAS.iter().position(|(known, ..)| *known == area).unwrap_or(0);
        let Some(frame) = self.place_of(&self.areas[index].0) else { return };
        let chips = self.chips(index);
        let y = match (chips.get(place), chips.last()) {
            (Some(next), _) => next.y - 2.0,
            (None, Some(last)) => last.bottom(),
            (None, None) => frame.y + 4.0,
        };
        Canvas::set_left(&self.line, frame.x + 2.0);
        Canvas::set_top(&self.line, y.clamp(frame.y + 1.0, frame.bottom() - 3.0));
        self.line.set_width((frame.width - 4.0).max(0.0));
        self.line.set_is_visible(true);
    }

    fn hide_marks(&self) {
        self.ghost.set_is_visible(false);
        self.line.set_is_visible(false);
    }

    fn released(&self, e: &PointerReleasedEventArgs) {
        let Some(drag) = self.drag.take().filter(|drag| drag.is_moved) else { return };
        e.pointer().capture(None);
        e.set_handled(true);
        self.hide_marks();
        // An item that moves down within its area leaves its own place.
        let own = |area: Area| {
            let shown = self.shown.borrow();
            let table = &shown.as_ref()?.draft;
            match drag.item {
                Item::Value(at) if area == Area::Values => Some(at),
                Item::Axis(known, field) if known == area => match area {
                    Area::Filters => table.pages.iter().position(|page| AxisField::Field(page.field) == field),
                    Area::Columns => table.columns.iter().position(|known| *known == field),
                    Area::Rows => table.rows.iter().position(|known| *known == field),
                    Area::Values => None,
                },
                _ => None,
            }
        };
        let target =
            drag.target.map(|(area, place)| (area, own(area).map_or(place, |own| place - usize::from(place > own)), own(area)));
        match target {
            // It is where it was.
            Some((_, place, Some(own))) if place == own => {}
            // A field of the list that is dropped beside the areas stays as it is.
            None if matches!(drag.item, Item::Field(_)) => {}
            _ => self.put(drag.item, target.map(|(area, place, _)| (area, place))),
        }
    }

    /// The names in the four areas, from the filters to the values.
    #[cfg(test)]
    pub(in crate::editor) fn area_names(&self) -> [Vec<String>; 4] {
        std::array::from_fn(|index| {
            let chips = self.areas[index].1.children();
            chips.snapshot().iter().filter_map(|chip| AutomationProperties::get_name(chip)).collect()
        })
    }

    /// The names in the list of fields, with their checks.
    #[cfg(test)]
    pub(in crate::editor) fn field_places(&self) -> Vec<Rect> {
        self.fields.children().snapshot().iter().filter_map(|row| self.place_of(row)).collect()
    }

    #[cfg(test)]
    pub(in crate::editor) fn area_place(&self, index: usize) -> Option<Rect> {
        self.place_of(&self.areas[index].0)
    }

    #[cfg(test)]
    pub(in crate::editor) fn defer_check(&self) -> &Ref<CheckBox> {
        &self.defers
    }

    #[cfg(test)]
    pub(in crate::editor) fn run_update(&self) {
        self.commit();
    }

    #[cfg(test)]
    pub(in crate::editor) fn search_box(&self) -> &Ref<TextBox> {
        &self.search
    }
}

impl SpreadsheetEditor {
    /// Shows the list of fields beside the cells, if the active cell is in a pivot table.
    pub(in crate::editor) fn update_fields(&self) {
        let pivot = self.active_pivot().filter(|pivot| self.shows_pivot_fields() && !pivot.table().is_fixed);
        let is_allowed = pivot.is_some()
            && self
                .session()
                .and_then(|session| session.read_sheet(|_, sheet| !sheet.protection.is_enabled || sheet.protection.pivot_tables))
                == Some(true);
        // Another pane can be in its place.
        let has_other = self.side.get().is_some();
        let list = self.pivot_field_list();
        list.set_is_visible(is_allowed && !has_other);
        if let Some(pane) = &self.parts.borrow().pane {
            pane.set_is_visible(is_allowed || has_other);
        }
        match pivot.filter(|_| is_allowed) {
            Some(pivot) => list.show(&pivot),
            None => {
                list.shown.take();
            }
        }
    }
}
