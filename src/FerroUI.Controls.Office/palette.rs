//! The palette of colors, and the button that opens it.

use crate::icons::OfficeIcon;
use crate::palette_color::{PaletteColor, STANDARD_COLORS, THEME_COLORS};
use crate::tiles::{line, solid, subscribe, Tile, TileGallery, TileGroup};
use ferroui_base::input::InputElementImpl;
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::{HorizontalAlignment, LayoutableImpl, Orientation, VerticalAlignment};
use ferroui_base::media::{Color, DrawingContext};
use ferroui_base::reactive::Subscription;
use ferroui_base::utilities::HandlerList;
use ferroui_base::{
    ferro_class, ferro_impl_classes, instantiate, FerroObjectImpl, Rect, Ref, Size, StaticType, StyledElementImpl,
    Thickness, TypeInfo, VisualImpl,
};
use ferroui_controls::primitives::TemplatedControlImpl;
use ferroui_controls::{
    Border, Button, ButtonImpl, ContentControlImpl, Control, ControlImpl, Decorator, DropDownButton, Flyout,
    StackPanel, TextBlock,
};
use ferroui_controls_color_picker::{ColorSpectrumShape, ColorView};
use ferroui_drawingml::color::{ColorContext, ColorMap, ColorScheme};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// How many colors are kept that were used last.
const RECENT: usize = 10;
const TILE: f64 = 18.0;
const SPACING: f64 = 3.0;

ferroui_base::ferro_thread_local! {
    static RECENT_COLORS: RefCell<Vec<u32>> = const { RefCell::new(Vec::new()) };
}

/// The colors that were used last and are neither of the theme nor standard ones, the last one
/// first. All palettes of the application have the same.
pub fn recent_colors() -> Vec<u32> {
    RECENT_COLORS.with_borrow(Clone::clone)
}

/// Puts a color in front of the ones that were used last.
pub fn remember_color(color: PaletteColor) {
    let PaletteColor::Rgb(value) = color else { return };
    if STANDARD_COLORS.iter().all(|(_, known)| *known != value) {
        RECENT_COLORS.with_borrow_mut(|recent| {
            recent.retain(|known| *known != value);
            recent.insert(0, value);
            recent.truncate(RECENT);
        });
    }
}

/// The part of a tile with its color, with an edge that is seen on every background.
fn swatch(color: Color) -> impl Fn(&mut DrawingContext, Rect) {
    move |context, rect| {
        let edge = line(Color::from_argb(0x60, 0x80, 0x80, 0x80), 1.0);
        context.draw_rectangle(Some(&solid(color)), Some(&edge), rect.inflate(-0.5), 0.0, 0.0, &Default::default());
    }
}

/// The colors to choose from.
#[repr(C)]
pub struct ColorPalette {
    base: Decorator,
    automatic: Ref<Button>,
    automatic_swatch: Ref<Border>,
    gallery: Ref<TileGallery>,
    none: Ref<Button>,
    more: Ref<Button>,
    dropper: Ref<Button>,
    chooser: Ref<StackPanel>,
    /// Made when other colors are asked for.
    view: RefCell<Option<Ref<ColorView>>>,
    scheme: RefCell<(ColorScheme, ColorMap)>,
    colors: RefCell<Vec<PaletteColor>>,
    selected: Cell<Option<PaletteColor>>,
    picked: Rc<HandlerList<dyn Fn(PaletteColor)>>,
    previewed: Rc<HandlerList<dyn Fn(Option<PaletteColor>)>>,
    drops: Rc<HandlerList<dyn Fn()>>,
}

ferro_class!(ColorPalette: Decorator);
ferroui_base::ferro_class_info!(ColorPalette { new: ColorPalette::new, markup: { namespace: "FerroUI.Controls" } });
ferro_impl_classes!(ColorPalette: StyledElementImpl, InteractiveImpl, FerroObjectImpl, ControlImpl, VisualImpl);
ferro_impl_classes!(ColorPalette: LayoutableImpl, InputElementImpl);

/// A flat button that is as wide as the flyout it is in, with something in front of its text.
pub fn flyout_row(text: &str, picture: Option<&Control>) -> Ref<Button> {
    let button = Button::new();
    let content = StackPanel::new();
    content.set_orientation(Orientation::Horizontal);
    content.set_spacing(8.0);
    if let Some(picture) = picture {
        content.children().add(picture.to_ref());
    }
    let label = TextBlock::new();
    label.set_text(Some(text));
    label.set_vertical_alignment(VerticalAlignment::Center);
    content.children().add(label);
    button.set_content(Some(Rc::new(content)));
    button.set_horizontal_alignment(HorizontalAlignment::Stretch);
    button.set_horizontal_content_alignment(HorizontalAlignment::Left);
    button.set_background(Some(solid(Color::from_argb(0, 0, 0, 0))));
    button.set_border_thickness(Thickness::uniform(0.0));
    button.set_padding(Thickness::new(4.0, 4.0, 4.0, 4.0));
    // One that is off is flat too.
    let resources = button.resources();
    for name in ["ButtonBackgroundDisabled", "ButtonBorderBrushDisabled"] {
        resources.add_value(name, solid(Color::from_argb(0, 0, 0, 0)));
    }
    button
}

impl ColorPalette {
    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        let swatch = Border::new();
        swatch.set_width(TILE);
        swatch.set_height(TILE);
        Self {
            base: Decorator::construct(),
            automatic: flyout_row("Automatic", Some(&swatch)),
            automatic_swatch: swatch,
            gallery: TileGallery::new(),
            none: flyout_row("None", None),
            more: flyout_row("More Colors…", None),
            dropper: flyout_row(
                "Eyedropper",
                OfficeIcon::of("Eyedropper").map(|icon| icon.upcast::<Control>()).as_deref(),
            ),
            chooser: StackPanel::new(),
            view: RefCell::default(),
            scheme: RefCell::new((ColorScheme::default(), ColorMap::default())),
            colors: RefCell::default(),
            selected: Cell::new(None),
            picked: Rc::new(HandlerList::new()),
            previewed: Rc::new(HandlerList::new()),
            drops: Rc::new(HandlerList::new()),
        }
    }

    pub fn new() -> Ref<Self> {
        let this = instantiate!(Self::construct());
        let stack = StackPanel::new();
        stack.set_spacing(2.0);
        for child in [
            this.automatic.clone().upcast::<Control>(),
            this.gallery.clone().upcast(),
            this.none.clone().upcast(),
            this.more.clone().upcast(),
            this.dropper.clone().upcast(),
            this.chooser.clone().upcast(),
        ] {
            stack.children().add(child);
        }
        this.set_child(Some(stack.upcast::<Control>()));
        this.automatic.set_is_visible(false);
        this.none.set_is_visible(false);
        this.chooser.set_is_visible(false);
        this.dropper.set_is_visible(false);
        this.gallery.set_tile_size(TILE, TILE);
        this.gallery.set_tile_spacing(SPACING);
        this.gallery.set_columns(THEME_COLORS.len() as i32);
        let weak = this.downgrade();
        this.gallery
            .picked(move |index| {
                let this = weak.upgrade();
                let color = this.as_ref().and_then(|this| this.colors.borrow().get(index).copied());
                if let (Some(this), Some(color)) = (this, color) {
                    this.pick(color);
                }
            })
            .detach();
        let weak = this.downgrade();
        this.gallery
            .previewed(move |index| {
                let Some(this) = weak.upgrade() else { return };
                let color = index.and_then(|index| this.colors.borrow().get(index).copied());
                this.preview(color);
            })
            .detach();
        for (button, color) in [(&this.automatic, PaletteColor::Automatic), (&this.none, PaletteColor::None)] {
            let weak = this.downgrade();
            button.click(move |_, _| {
                if let Some(this) = weak.upgrade() {
                    this.pick(color);
                }
            });
        }
        let weak = this.downgrade();
        this.more.click(move |_, _| {
            if let Some(this) = weak.upgrade() {
                this.show_all_colors();
            }
        });
        let weak = this.downgrade();
        this.dropper.click(move |_, _| {
            let Some(this) = weak.upgrade() else { return };
            for (_, handler) in this.drops.snapshot().iter() {
                handler();
            }
        });
        this.update();
        this
    }

    /// The colors of the theme, and what the names of the document stand for in it.
    pub fn set_scheme(&self, scheme: &ColorScheme, map: &ColorMap) {
        let is_same = {
            let known = self.scheme.borrow();
            known.0 == *scheme && known.1 == *map
        };
        if !is_same {
            self.scheme.replace((scheme.clone(), map.clone()));
            self.update();
        }
    }

    /// Offers the automatic color, which is seen beside it.
    pub fn set_automatic(&self, color: Option<Color>) {
        self.automatic.set_is_visible(color.is_some());
        self.automatic_swatch.set_background(color.map(solid));
    }

    /// Offers no color at all, under a name such as "No Fill".
    pub fn set_none(&self, name: Option<&str>) {
        self.none.set_is_visible(name.is_some());
        if let Some(name) = name {
            self.none.set_content(Some(Rc::new(name.to_owned())));
        }
    }

    /// Offers to take a color from what is on the screen. What the palette is for finds it, and gives
    /// it to [`pick`](Self::pick).
    pub fn set_has_eyedropper(&self, value: bool) {
        self.dropper.set_is_visible(value);
    }

    /// Calls a handler when a color is to be taken from the screen.
    pub fn eyedropper_requested(&self, handler: impl Fn() + 'static) -> Subscription {
        subscribe(&self.drops, Rc::new(handler))
    }

    pub fn selected(&self) -> Option<PaletteColor> {
        self.selected.get()
    }

    /// Marks a color as the one that is used.
    pub fn set_selected(&self, color: Option<PaletteColor>) {
        self.selected.set(color);
        self.update();
    }

    /// Calls a handler with a color that was chosen.
    pub fn picked(&self, handler: impl Fn(PaletteColor) + 'static) -> Subscription {
        subscribe(&self.picked, Rc::new(handler))
    }

    /// Calls a handler with the color under the pointer, and with `None` when it leaves.
    pub fn previewed(&self, handler: impl Fn(Option<PaletteColor>) + 'static) -> Subscription {
        subscribe(&self.previewed, Rc::new(handler))
    }

    /// A color on the screen.
    pub fn resolve(&self, color: PaletteColor) -> Option<Color> {
        let scheme = self.scheme.borrow();
        color.resolve(&ColorContext { scheme: &scheme.0, map: &scheme.1, placeholder: None })
    }

    #[cfg(test)]
    pub(crate) fn gallery_for_tests(&self) -> &Ref<TileGallery> {
        &self.gallery
    }

    /// Shows a color as the one under the pointer, or none.
    pub fn preview(&self, color: Option<PaletteColor>) {
        for (_, handler) in self.previewed.snapshot().iter() {
            handler(color);
        }
    }

    /// Chooses a color as a click does.
    pub fn pick(&self, color: PaletteColor) {
        remember_color(color);
        self.set_selected(Some(color));
        for (_, handler) in self.picked.snapshot().iter() {
            handler(color);
        }
    }

    /// Makes the tiles again: the colors that were used last can be others.
    pub fn update(&self) {
        let (mut colors, mut groups) = (Vec::new(), Vec::new());
        let mut add = |title: &str, list: Vec<PaletteColor>| {
            let tile = |color: &PaletteColor| {
                Tile::new(color.name(), swatch(self.resolve(*color).unwrap_or(Color::from_rgb(0, 0, 0))))
            };
            groups.push(TileGroup::new(title, list.iter().map(tile).collect()));
            colors.extend(list);
        };
        let black = Color::from_rgb(0, 0, 0);
        let base = THEME_COLORS.map(|color| PaletteColor::Theme(color, 0));
        let changes = base.map(|color| PaletteColor::changes(self.resolve(color).unwrap_or(black)));
        let others = (0..5).flat_map(|row| {
            THEME_COLORS.iter().zip(&changes).map(move |(color, changes)| PaletteColor::Theme(*color, changes[row]))
        });
        add("Theme Colors", base.into_iter().chain(others).collect());
        add("Standard Colors", STANDARD_COLORS.iter().map(|(_, value)| PaletteColor::Rgb(*value)).collect());
        add("Recent Colors", recent_colors().into_iter().map(PaletteColor::Rgb).collect());
        let selected = self.selected.get().and_then(|color| colors.iter().position(|known| *known == color));
        self.colors.replace(colors);
        self.gallery.set_groups(groups);
        self.gallery.set_selected(selected);
    }

    /// Opens the view with every color under the palette.
    fn show_all_colors(&self) {
        self.chooser.set_is_visible(!self.chooser.is_visible());
        let start =
            self.selected.get().and_then(|color| self.resolve(color)).unwrap_or(Color::from_rgb(0x44, 0x72, 0xC4));
        if let Some(view) = self.view.borrow().as_ref() {
            view.set_color(start);
            return;
        }
        let view = ColorView::new();
        view.set_is_alpha_enabled(false);
        view.set_is_color_palette_visible(false);
        view.set_color_spectrum_shape(ColorSpectrumShape::Box);
        view.set_color(start);
        let take = Button::new();
        take.set_content(Some(Rc::new("Use This Color".to_owned())));
        take.set_horizontal_alignment(HorizontalAlignment::Right);
        let weak = self.to_ref().downgrade();
        take.click(move |_, _| {
            let Some(this) = weak.upgrade() else { return };
            let color = this.view.borrow().as_ref().map(|view| view.color());
            if let Some(color) = color {
                this.chooser.set_is_visible(false);
                this.pick(PaletteColor::of_color(color));
            }
        });
        self.chooser.set_spacing(6.0);
        self.chooser.children().add(view.clone());
        self.chooser.children().add(take);
        *self.view.borrow_mut() = Some(view);
    }
}

/// A button that shows a color and opens the palette.
#[repr(C)]
pub struct ColorButton {
    base: DropDownButton,
    palette: Ref<ColorPalette>,
    flyout: Ref<Flyout>,
    swatch: Ref<Swatch>,
}

ferro_class!(ColorButton: DropDownButton);
ferroui_base::ferro_class_info!(ColorButton { new: ColorButton::new, markup: { namespace: "FerroUI.Controls" } });
ferro_impl_classes!(ColorButton: InteractiveImpl, FerroObjectImpl, ControlImpl, VisualImpl, LayoutableImpl);
ferro_impl_classes!(ColorButton: InputElementImpl, TemplatedControlImpl, ContentControlImpl, ButtonImpl);

impl StyledElementImpl for ColorButton {
    fn style_key_override(_this: &Self) -> &'static TypeInfo {
        <DropDownButton as StaticType>::TYPE
    }
}

impl ColorButton {
    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self {
            base: DropDownButton::construct(),
            palette: ColorPalette::new(),
            flyout: Flyout::new(),
            swatch: Swatch::new(),
        }
    }

    pub fn new() -> Ref<Self> {
        let this = instantiate!(Self::construct());
        this.set_content(Some(Rc::new(this.swatch.clone())));
        this.flyout.set_content(Some(Rc::new(this.palette.clone())));
        this.set_flyout(Some(this.flyout.clone().upcast()));
        let palette = this.palette.downgrade();
        this.flyout
            .opening(move |_| {
                if let Some(palette) = palette.upgrade() {
                    palette.update();
                }
            })
            .detach();
        let weak = this.downgrade();
        this.palette
            .picked(move |color| {
                if let Some(this) = weak.upgrade() {
                    this.flyout.hide();
                    this.show(Some(color));
                }
            })
            .detach();
        let weak = this.downgrade();
        this.palette
            .eyedropper_requested(move || {
                if let Some(this) = weak.upgrade() {
                    this.flyout.hide();
                }
            })
            .detach();
        this
    }

    /// The palette that the button opens, whose `picked` tells what was chosen.
    pub fn palette(&self) -> &Ref<ColorPalette> {
        &self.palette
    }

    /// Shows the color something has now; `None` when there are several.
    pub fn set_color(&self, color: Option<PaletteColor>) {
        if self.palette.selected() != color {
            self.palette.set_selected(color);
        }
        self.show(color);
    }

    fn show(&self, color: Option<PaletteColor>) {
        self.swatch.set_color(color.and_then(|color| self.palette.resolve(color)));
    }
}

/// The picture of a color in a button. Without one there is a line through it.
#[repr(C)]
pub struct Swatch {
    base: Control,
    color: Cell<Option<Color>>,
}

ferro_class!(Swatch: Control);
ferroui_base::ferro_class_info!(Swatch { new: Swatch::new });
ferro_impl_classes!(Swatch: StyledElementImpl, InteractiveImpl, ControlImpl, FerroObjectImpl, InputElementImpl);

impl LayoutableImpl for Swatch {
    fn measure_override(_this: &Self, _available: Size) -> Size {
        Size::new(32.0, 16.0)
    }
}

impl VisualImpl for Swatch {
    fn render(this: &Self, context: &mut DrawingContext) {
        let rect = Rect::from_size(this.bounds().size());
        match this.color.get() {
            Some(color) => swatch(color)(context, rect),
            None => {
                swatch(Color::from_argb(0, 0, 0, 0))(context, rect);
                let pen = line(Color::from_rgb(0xD0, 0x3A, 0x3A), 1.0);
                context.draw_line(&pen, rect.bottom_left(), rect.top_right());
            }
        }
    }
}

impl Swatch {
    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self { base: Control::construct(), color: Cell::new(None) }
    }

    pub fn new() -> Ref<Self> {
        instantiate!(Self::construct())
    }

    fn set_color(&self, color: Option<Color>) {
        if self.color.replace(color) != color {
            self.invalidate_visual();
        }
    }
}
