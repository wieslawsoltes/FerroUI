//! The application and the window of the benchmark, and what is put in it.

use ferroui_base::data::{BindingBase, ReflectionBinding};
use ferroui_base::data::model::Model;
use ferroui_base::threading::Dispatcher;
use ferroui_base::{ferro_model, BoxedValue, Ref, Thickness};
use ferroui_controls::{
    AppBuilder, Application, AssignedBinding, Border, Button, CheckBox, Control, Decorator, GridLength, GridUnitType, ItemsSource,
    ListBox, ListBoxItem, StackPanel, TableView, TableViewColumn, TextBlock, TextBox, Window,
};
use ferroui_controls::presenters::ContentPresenter;
use ferroui_platform_integration::headless::{FerroHeadlessPlatform, FerroHeadlessPlatformExtensions, FerroHeadlessPlatformOptions};
use ferroui_themes_fluent::FluentTheme;
use std::rc::Rc;

/// A shown window on the headless platform, whose compositor and its server run and whose frames draw nothing.
pub struct Scene {
    pub window: Ref<Window>,
    /// What a case is put in.
    pub host: Ref<Decorator>,
}

impl Scene {
    pub fn new() -> Self {
        assert_eq!(ferroui_capi::ferro_init(), ferroui_capi::FERRO_OK);
        // A frame is drawn when the benchmark asks.
        FerroHeadlessPlatform::use_manual_time();
        let builder = AppBuilder::configure::<Application>()
            .use_headless(FerroHeadlessPlatformOptions::default())
            .setup_without_starting();
        builder.instance().expect("the application").styles().add(FluentTheme::new().as_style());
        let (window, host) = (Window::new(), Decorator::new());
        // High enough that every row of a list is shown.
        window.set_width(2_000.0);
        window.set_height(30_000.0);
        window.set_content(Some(Control::boxed(&host)));
        window.show();
        let scene = Self { window, host };
        scene.settle();
        scene
    }

    /// The styles, the templates and the layout of what is in the window.
    pub fn lay_out(&self) {
        self.window.update_layout();
    }

    /// A frame: what changed is recorded, goes to the server, and is drawn.
    pub fn draw(&self) {
        Dispatcher::ui_thread().run_jobs(None);
        FerroHeadlessPlatform::force_render_timer_tick(1);
        Dispatcher::ui_thread().run_jobs(None);
    }

    /// Frames without a change, after which nothing waits any more.
    pub fn settle(&self) {
        for _ in 0..4 {
            FerroHeadlessPlatform::advance_time(std::time::Duration::from_secs(2));
            self.draw();
        }
    }
}

fn boxed(text: String) -> Option<BoxedValue> {
    Some(Rc::new(text) as BoxedValue)
}

/// An element as an application has it, the `index`th of its kind; every text is its own.
pub fn element(kind: &str, index: usize) -> Ref<Control> {
    match kind {
        "TextBlock" => {
            let element = TextBlock::new();
            element.set_text(Some(&format!("Text {index}")));
            element.upcast()
        }
        "Border" => {
            let element = Border::new();
            element.set_background(Some(brush()));
            element.set_padding(Thickness::uniform(4.0));
            element.upcast()
        }
        "Border, empty" => Border::new().upcast(),
        "StackPanel" => StackPanel::new().upcast(),
        "ContentPresenter" => {
            let element = ContentPresenter::new();
            element.set_content(boxed(format!("Content {index}")));
            element.upcast()
        }
        "Button" => {
            let element = Button::new();
            element.set_content(boxed(format!("Button {index}")));
            element.upcast()
        }
        "Button, Click" => {
            let element = Button::new();
            element.set_content(boxed(format!("Button {index}")));
            element.click(move |_, _| { std::hint::black_box(index); });
            element.upcast()
        }
        "TextBox" => {
            let element = TextBox::new();
            element.set_text(Some(&format!("Value {index}")));
            element.upcast()
        }
        "CheckBox" => {
            let element = CheckBox::new();
            element.set_content(boxed(format!("Choice {index}")));
            element.upcast()
        }
        "ListBoxItem" => {
            let element = ListBoxItem::new();
            element.set_content(boxed(format!("Item {index}")));
            element.upcast()
        }
        _ => panic!("the kind {kind}"),
    }
}

/// One brush for all borders, as a resource of an application is.
fn brush() -> Rc<dyn ferroui_base::media::IBrush> {
    ferroui_base::ferro_thread_local! {
        static BRUSH: Rc<dyn ferroui_base::media::IBrush> =
            Rc::new(ferroui_base::media::immutable::ImmutableSolidColorBrush::new(ferroui_base::media::Color::from_uint32(0xFF33_6699)));
    }
    BRUSH.with(Rc::clone)
}

pub const KINDS: [&str; 10] = [
    "TextBlock", "Border", "Border, empty", "StackPanel", "ContentPresenter", "Button", "Button, Click", "TextBox", "CheckBox", "ListBoxItem",
];

/// A page of an application: of ten elements three texts, two buttons, a border around a text, a panel, a check box, a text
/// box and an item.
pub fn page(count: usize) -> Vec<Ref<Control>> {
    const MIX: [&str; 10] = [
        "TextBlock", "Button", "Border", "TextBlock", "StackPanel", "CheckBox", "TextBlock", "Button", "TextBox", "ListBoxItem",
    ];
    (0..count).map(|index| element(MIX[index % MIX.len()], index)).collect()
}

struct Row {
    name: String,
    kind: String,
    size: String,
    date: String,
}

ferro_model!(Row, |b| b
    .read_only::<ferroui_base::data::core::Value<String>>("Name", |row| row.name.clone())
    .read_only::<ferroui_base::data::core::Value<String>>("Kind", |row| row.kind.clone())
    .read_only::<ferroui_base::data::core::Value<String>>("Size", |row| row.size.clone())
    .read_only::<ferroui_base::data::core::Value<String>>("Date", |row| row.date.clone()));

pub fn items(kind: &str, count: usize) -> ItemsSource {
    match kind {
        "ListBox row" => ItemsSource::from_values((0..count).map(|index| format!("Item {index}"))),
        _ => ItemsSource::from_items((0..count).map(|index| {
            let row = Row {
                name: format!("Name {index}"),
                kind: format!("Kind {index}"),
                size: format!("{index} KB"),
                date: format!("Date {index}"),
            };
            Some(Model::new_model(row) as BoxedValue)
        })),
    }
}

/// A list or a table without rows.
pub enum Rows {
    List(Ref<ListBox>),
    Table(Ref<TableView>),
}

impl Rows {
    pub fn new(kind: &str) -> Self {
        if kind == "ListBox row" {
            return Rows::List(ListBox::new());
        }
        let table = TableView::new();
        for name in ["Name", "Kind", "Size", "Date"] {
            let column = TableViewColumn::new();
            column.set_header(boxed(name.to_string()));
            column.set_width(GridLength::new(200.0, GridUnitType::Pixel));
            let binding: Rc<dyn BindingBase> = ReflectionBinding::new(name);
            column.set_binding(Some(AssignedBinding::new(binding)));
            table.columns().add(column);
        }
        Rows::Table(table)
    }

    pub fn control(&self) -> Ref<Control> {
        match self {
            Rows::List(list) => list.clone().upcast(),
            Rows::Table(table) => table.clone().upcast(),
        }
    }

    pub fn show(&self, items: Option<ItemsSource>) {
        match self {
            Rows::List(list) => list.set_items_source(items),
            Rows::Table(table) => table.set_items_source(items),
        }
    }

    pub fn shown(&self) -> usize {
        match self {
            Rows::List(list) => list.get_realized_containers().len(),
            Rows::Table(table) => table.get_realized_containers().len(),
        }
    }
}
