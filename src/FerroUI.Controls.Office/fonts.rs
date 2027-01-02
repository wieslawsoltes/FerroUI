//! Boxes for a font and its size.

use crate::tiles::subscribe;
use ferroui_base::input::InputElementImpl;
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::LayoutableImpl;
use ferroui_base::media::{FontFamily, FontManager};
use ferroui_base::reactive::Subscription;
use ferroui_base::utilities::HandlerList;
use ferroui_base::{
    ferro_class, ferro_impl_classes, instantiate, BoxedValue, FerroObjectImpl, Ref, StaticType, StyledElementImpl,
    TypeInfo, VisualImpl,
};
use ferroui_controls::primitives::{SelectingItemsControlImpl, TemplatedControlImpl};
use ferroui_controls::templates::FuncDataTemplate;
use ferroui_controls::{ComboBox, Control, ControlImpl, ItemsControlImpl, ItemsSource, TextBlock};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// The sizes of the list, in points.
pub const FONT_SIZES: [f64; 20] = [
    8.0, 9.0, 10.0, 10.5, 11.0, 12.0, 14.0, 16.0, 18.0, 20.0, 24.0, 28.0, 32.0, 36.0, 40.0, 44.0, 48.0, 54.0, 60.0,
    66.0,
];

/// How many fonts are kept that were used last.
const RECENT: usize = 6;

ferroui_base::ferro_thread_local! {
    static RECENT_FONTS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

/// Chooses a font by its name. The names in the list are written in their own fonts; the fonts of
/// the theme come first, and then the ones that were used last.
#[repr(C)]
pub struct FontBox {
    base: ComboBox,
    theme: RefCell<Vec<String>>,
    /// The name that is shown, and what was chosen last.
    shown: RefCell<String>,
    is_showing: Cell<bool>,
    #[allow(clippy::type_complexity)]
    picked: Rc<HandlerList<dyn Fn(&str)>>,
}

ferro_class!(FontBox: ComboBox);
ferroui_base::ferro_class_info!(FontBox { new: FontBox::new, markup: { namespace: "FerroUI.Controls" } });
ferro_impl_classes!(FontBox: InteractiveImpl, FerroObjectImpl, ControlImpl, VisualImpl, LayoutableImpl);
ferro_impl_classes!(FontBox: InputElementImpl, TemplatedControlImpl, ItemsControlImpl, SelectingItemsControlImpl);

impl StyledElementImpl for FontBox {
    fn style_key_override(_this: &Self) -> &'static TypeInfo {
        <ComboBox as StaticType>::TYPE
    }
}

fn text_of(value: Option<BoxedValue>) -> Option<String> {
    value.and_then(|value| value.downcast_ref::<String>().cloned())
}

impl FontBox {
    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self {
            base: ComboBox::construct(),
            theme: RefCell::default(),
            shown: RefCell::default(),
            is_showing: Cell::new(false),
            picked: Rc::new(HandlerList::new()),
        }
    }

    pub fn new() -> Ref<Self> {
        let this = instantiate!(Self::construct());
        this.set_is_editable(true);
        this.set_min_width(140.0);
        let name = |name: &String, _: &_| {
            let text = TextBlock::new();
            text.set_text(Some(name.as_str()));
            text.set_font_family(FontFamily::from(name.as_str()));
            text.set_font_size(15.0);
            Some(text.upcast::<Control>())
        };
        this.set_item_template(Some(FuncDataTemplate::for_type::<String>(name, false)));
        let weak = this.downgrade();
        this.drop_down_opened(move || {
            if let Some(this) = weak.upgrade() {
                this.fill();
            }
        })
        .detach();
        let weak = this.downgrade();
        this.selection_changed(move |_, _| {
            if let Some(this) = weak.upgrade() {
                if let Some(name) = text_of(this.selected_item()) {
                    this.choose(&name);
                }
            }
        });
        let weak = this.downgrade();
        this.text_submitted(move |args| {
            if let Some(this) = weak.upgrade() {
                this.choose(args.text().trim());
                args.set_handled(true);
            }
        })
        .detach();
        this
    }

    /// The fonts of the theme, which come first.
    pub fn set_theme_fonts(&self, fonts: &[&str]) {
        *self.theme.borrow_mut() = fonts.iter().map(|font| (*font).to_owned()).collect();
    }

    /// Calls a handler with the name of a font that was chosen or written.
    pub fn picked(&self, handler: impl Fn(&str) + 'static) -> Subscription {
        subscribe(&self.picked, Rc::new(handler))
    }

    /// Shows the font something has now; `None` when there are several.
    pub fn set_font(&self, name: Option<&str>) {
        let name = name.unwrap_or_default();
        if *self.shown.borrow() == name && self.text().as_deref() == Some(name) {
            return;
        }
        name.clone_into(&mut self.shown.borrow_mut());
        self.is_showing.set(true);
        self.set_selected_index(-1);
        self.set_text(Some(name.to_owned()));
        self.is_showing.set(false);
    }

    /// Fills the list when it is opened: the fonts of the system take a while to read.
    fn fill(&self) {
        let mut names: Vec<String> = Vec::new();
        let recent = RECENT_FONTS.with_borrow(Clone::clone);
        names.extend(self.theme.borrow().iter().cloned());
        names.extend(recent.into_iter().filter(|name| !self.theme.borrow().contains(name)));
        let mut all: Vec<String> = FontManager::current()
            .system_fonts()
            .font_families()
            .iter()
            .map(|family| family.name().to_owned())
            .collect();
        all.sort_by_key(|name| name.to_lowercase());
        all.dedup();
        names.extend(all);
        self.is_showing.set(true);
        let values: Vec<BoxedValue> = names.into_iter().map(|name| Rc::new(name) as BoxedValue).collect();
        self.set_items_source(Some(ItemsSource::from_values(values)));
        self.set_text(Some(self.shown.borrow().clone()));
        self.is_showing.set(false);
    }

    fn choose(&self, name: &str) {
        if self.is_showing.get() || name.is_empty() || *self.shown.borrow() == name {
            return;
        }
        name.clone_into(&mut self.shown.borrow_mut());
        RECENT_FONTS.with_borrow_mut(|recent| {
            recent.retain(|known| known != name);
            recent.insert(0, name.to_owned());
            recent.truncate(RECENT);
        });
        for (_, handler) in self.picked.snapshot().iter() {
            handler(name);
        }
    }
}

/// Chooses the size of a font in points, from a list or as a number.
#[repr(C)]
pub struct FontSizeBox {
    base: ComboBox,
    shown: RefCell<String>,
    is_showing: Cell<bool>,
    picked: Rc<HandlerList<dyn Fn(f64)>>,
}

ferro_class!(FontSizeBox: ComboBox);
ferroui_base::ferro_class_info!(FontSizeBox { new: FontSizeBox::new, markup: { namespace: "FerroUI.Controls" } });
ferro_impl_classes!(FontSizeBox: InteractiveImpl, FerroObjectImpl, ControlImpl, VisualImpl, LayoutableImpl);
ferro_impl_classes!(FontSizeBox: InputElementImpl, TemplatedControlImpl, ItemsControlImpl, SelectingItemsControlImpl);

impl StyledElementImpl for FontSizeBox {
    fn style_key_override(_this: &Self) -> &'static TypeInfo {
        <ComboBox as StaticType>::TYPE
    }
}

impl FontSizeBox {
    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self {
            base: ComboBox::construct(),
            shown: RefCell::default(),
            is_showing: Cell::new(false),
            picked: Rc::new(HandlerList::new()),
        }
    }

    pub fn new() -> Ref<Self> {
        let this = instantiate!(Self::construct());
        this.set_is_editable(true);
        this.set_min_width(64.0);
        let sizes: Vec<BoxedValue> = FONT_SIZES.iter().map(|size| Rc::new(size.to_string()) as BoxedValue).collect();
        this.set_items_source(Some(ItemsSource::from_values(sizes)));
        let weak = this.downgrade();
        this.selection_changed(move |_, _| {
            if let Some(this) = weak.upgrade() {
                if let Some(size) = text_of(this.selected_item()) {
                    this.choose(&size);
                }
            }
        });
        let weak = this.downgrade();
        this.text_submitted(move |args| {
            if let Some(this) = weak.upgrade() {
                this.choose(args.text());
                args.set_handled(true);
            }
        })
        .detach();
        this
    }

    /// Calls a handler with a size that was chosen or written.
    pub fn picked(&self, handler: impl Fn(f64) + 'static) -> Subscription {
        subscribe(&self.picked, Rc::new(handler))
    }

    /// Shows the size something has now; with `is_least` there are larger ones as well, and `None`
    /// shows nothing.
    pub fn set_size(&self, size: Option<f64>, is_least: bool) {
        let text = match size {
            Some(size) => format!("{}{}", (size * 10.0).round() / 10.0, if is_least { "+" } else { "" }),
            None => String::new(),
        };
        if *self.shown.borrow() == text && self.text().as_ref() == Some(&text) {
            return;
        }
        text.clone_into(&mut self.shown.borrow_mut());
        self.is_showing.set(true);
        self.set_selected_index(-1);
        self.set_text(Some(text));
        self.is_showing.set(false);
    }

    fn choose(&self, text: &str) {
        if self.is_showing.get() || *self.shown.borrow() == text {
            return;
        }
        let size = text.trim().trim_end_matches('+').replace(',', ".").parse::<f64>().ok();
        // The sizes that the formats can have.
        match size.filter(|size| (1.0..=4_000.0).contains(size)) {
            Some(size) => {
                text.clone_into(&mut self.shown.borrow_mut());
                for (_, handler) in self.picked.snapshot().iter() {
                    handler(size);
                }
            }
            None => {
                let shown = self.shown.borrow().clone();
                self.is_showing.set(true);
                self.set_text(Some(shown));
                self.is_showing.set(false);
            }
        }
    }
}
