//! Many small pictures to choose one from.

use crate::automation::{AutomationParts, PartChoice, PartState, PartsAutomationPeer};
use ferroui_base::input::{
    InputElement, InputElementImpl, InputElementImplExt, Key, KeyEventArgs, PointerEventArgs, PointerPressedEventArgs,
    PointerReleasedEventArgs, PointerUpdateKind,
};
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::{Layoutable, LayoutableImpl};
use ferroui_base::media::imaging::BitmapInterpolationMode;
use ferroui_base::media::immutable::{ImmutablePen, ImmutableSolidColorBrush};
use ferroui_base::media::{
    Color, DrawingContext, FlowDirection, FontFamily, FontStretch, FontStyle, FontWeight, FormattedText, IBrush,
    IImmutableBrush, IPen, PenLineCap, PenLineJoin, RenderOptions, TextAlignment, TextTrimming, Typeface,
};
use ferroui_base::reactive::{Disposable, IDisposable, Subscription};
use ferroui_base::utilities::{HandlerList, Locale};
use ferroui_base::{
    ferro_class, ferro_impl_classes, ferro_properties, instantiate, FerroObjectImpl, FerroProperty, Point, Rect, Ref,
    Size, StyledElementImpl, StyledProperty, Visual, VisualImpl, WeakRef,
};
use ferroui_controls::automation::peers::{AutomationControlType, AutomationPeer};
use ferroui_controls::documents::TextElement;
use ferroui_controls::{Control, ControlImpl, Panel, PanelImpl, ToolTip};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// Draws a tile into its rectangle.
pub type DrawTile = Rc<dyn Fn(&mut DrawingContext, Rect)>;

/// Where a gallery writes the names of its tiles.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum TileLabels {
    /// Only into their tool tips.
    #[default]
    None,
    /// Under each tile, in so much room.
    Below(f64),
    /// At the right of each tile, in so much room.
    Beside(f64),
}

/// Something to choose.
#[derive(Clone)]
pub struct Tile {
    /// What it is called: in its tool tip, and for who cannot see it.
    pub name: String,
    pub draw: DrawTile,
}

impl Tile {
    pub fn new(name: impl Into<String>, draw: impl Fn(&mut DrawingContext, Rect) + 'static) -> Self {
        Self { name: name.into(), draw: Rc::new(draw) }
    }
}

/// Tiles that belong together.
#[derive(Clone, Default)]
pub struct TileGroup {
    /// The line above them; nothing for a group without one.
    pub title: String,
    pub tiles: Vec<Tile>,
}

impl TileGroup {
    pub fn new(title: impl Into<String>, tiles: Vec<Tile>) -> Self {
        Self { title: title.into(), tiles }
    }
}

/// The height of a title with the room around it.
const TITLE: f64 = 24.0;

/// A tile in the order of all of them, with its place.
#[derive(Clone, Copy)]
struct Place {
    group: usize,
    tile: usize,
    rect: Rect,
}

/// A gallery of tiles in groups. It has one visual for all tiles, and another one that shows where
/// the pointer is, so nothing is drawn again while it moves.
#[repr(C)]
pub struct TileGallery {
    base: Panel,
    mark: Ref<TileMark>,
    groups: RefCell<Vec<TileGroup>>,
    places: RefCell<Vec<Place>>,
    titles: RefCell<Vec<(usize, f64)>>,
    labels: Cell<TileLabels>,
    hovered: Cell<Option<usize>>,
    pressed: Cell<Option<usize>>,
    picked: Rc<HandlerList<dyn Fn(usize)>>,
    previewed: Rc<HandlerList<dyn Fn(Option<usize>)>>,
}

ferro_class!(TileGallery: Panel);
ferroui_base::ferro_class_info!(TileGallery { new: TileGallery::new, markup: { namespace: "FerroUI.Controls" } });
ferro_impl_classes!(TileGallery: StyledElementImpl, InteractiveImpl, PanelImpl, FerroObjectImpl);

ferro_properties! {
    impl TileGallery {
        /// The size of a tile.
        pub fn tile_width_property() -> StyledProperty<f64> {
            FerroProperty::register::<Self, _>("TileWidth", 32.0)
        }

        pub fn tile_height_property() -> StyledProperty<f64> {
            FerroProperty::register::<Self, _>("TileHeight", 32.0)
        }

        /// How many tiles are beside each other; 0 for as many as there is room for.
        pub fn columns_property() -> StyledProperty<i32> {
            FerroProperty::register::<Self, _>("Columns", 0)
        }

        /// The room between two tiles.
        pub fn tile_spacing_property() -> StyledProperty<f64> {
            FerroProperty::register::<Self, _>("TileSpacing", 0.0)
        }

        /// The tile that is chosen, counted through all groups; -1 for none.
        pub fn selected_index_property() -> StyledProperty<i32> {
            FerroProperty::register::<Self, _>("SelectedIndex", -1)
        }
    }
}

#[ferroui_base::ferro_override]
impl ControlImpl for TileGallery {
    fn on_create_automation_peer(this: &Self) -> Ref<AutomationPeer> {
        let parts = Rc::new(GalleryParts(this.to_ref().downgrade()));
        PartsAutomationPeer::new(this, AutomationControlType::List, parts).upcast()
    }
}

/// The tiles by their numbers.
struct GalleryParts(WeakRef<TileGallery>);

impl AutomationParts for GalleryParts {
    fn name(&self) -> Option<String> {
        None
    }

    fn parts(&self, of: Option<u64>) -> Vec<u64> {
        let gallery = self.0.upgrade().filter(|_| of.is_none());
        (0..gallery.map_or(0, |gallery| gallery.count() as u64)).collect()
    }

    fn state(&self, part: u64) -> Option<PartState> {
        let gallery = self.0.upgrade()?;
        let index = usize::try_from(part).ok()?;
        let place = *gallery.places.borrow().get(index)?;
        let groups = gallery.groups.borrow();
        let group = groups.get(place.group)?;
        Some(PartState {
            kind: AutomationControlType::ListItem,
            name: group.tiles.get(place.tile)?.name.clone(),
            description: Some(group.title.clone()).filter(|title| !title.is_empty()),
            value: None,
            bounds: place.rect,
            is_selected: Some(gallery.selected() == Some(index)),
        })
    }

    fn choose(&self, part: u64, choice: PartChoice) -> bool {
        let Some(gallery) = self.0.upgrade().filter(|_| choice != PartChoice::Remove) else { return false };
        gallery.pick(part as usize);
        true
    }

    fn bring_into_view(&self, part: u64) {
        if let Some((gallery, rect)) =
            self.0.upgrade().and_then(|gallery| Some((gallery.clone(), gallery.place_of(part as usize)?)))
        {
            gallery.bring_into_view_rect(rect);
        }
    }
}

impl LayoutableImpl for TileGallery {
    fn measure_override(this: &Self, available: Size) -> Size {
        let size = this.place(available.width);
        this.mark.measure(size);
        size
    }

    fn arrange_override(this: &Self, final_size: Size) -> Size {
        this.place(final_size.width);
        this.mark.arrange(Rect::from_size(final_size));
        final_size
    }
}

impl VisualImpl for TileGallery {
    fn render(this: &Self, context: &mut DrawingContext) {
        let clear = solid(Color::from_argb(0, 255, 255, 255));
        context.draw_rectangle(
            Some(&clear),
            None,
            Rect::from_size(this.bounds().size()),
            0.0,
            0.0,
            &Default::default(),
        );
        let groups = this.groups.borrow();
        let foreground = this.foreground();
        for (group, top) in this.titles.borrow().iter() {
            let text = title(&groups[*group].title, this, &foreground);
            context.draw_text(&text, Point::new(2.0, top + (TITLE - text.height()) / 2.0));
        }
        let labels = this.labels.get();
        for place in this.places.borrow().iter() {
            let (tile, rect) = (&groups[place.group].tiles[place.tile], place.rect);
            let (picture, room) = match labels {
                TileLabels::None => (rect, None),
                TileLabels::Below(height) => {
                    let top = rect.height - height;
                    let room = Rect::new(rect.x + 2.0, rect.y + top, rect.width - 4.0, height);
                    (Rect::new(rect.x, rect.y, rect.width, top), Some((room, TextAlignment::Center)))
                }
                TileLabels::Beside(width) => {
                    let left = rect.width - width;
                    let room = Rect::new(rect.x + left + 8.0, rect.y, width - 12.0, rect.height);
                    (Rect::new(rect.x, rect.y, left, rect.height), Some((room, TextAlignment::Left)))
                }
            };
            (tile.draw)(context, picture);
            if let Some((room, alignment)) = room {
                let text = label(&tile.name, this, &foreground, room.size(), alignment);
                let gap = (room.height - text.height()).max(0.0) / 2.0;
                context.draw_text(&text, Point::new(room.x, room.y + gap));
            }
        }
    }
}

impl InputElementImpl for TileGallery {
    fn on_pointer_pressed(this: &Self, e: &PointerPressedEventArgs) {
        let point = e.get_current_point(Some(this)).properties.pointer_update_kind;
        if point == PointerUpdateKind::LeftButtonPressed {
            this.pressed.set(this.tile_at(e.get_position(Some(this))));
            e.set_handled(true);
        }
        Self::parent_on_pointer_pressed(this, e);
    }

    fn on_pointer_moved(this: &Self, e: &PointerEventArgs) {
        this.preview(this.tile_at(e.get_position(Some(this))));
        Self::parent_on_pointer_moved(this, e);
    }

    fn on_pointer_released(this: &Self, e: &PointerReleasedEventArgs) {
        let at = this.tile_at(e.get_position(Some(this)));
        if let Some(index) = this.pressed.take().filter(|pressed| at == Some(*pressed)) {
            e.set_handled(true);
            this.pick(index);
        }
        Self::parent_on_pointer_released(this, e);
    }

    fn on_pointer_exited(this: &Self, e: &PointerEventArgs) {
        this.preview(None);
        Self::parent_on_pointer_exited(this, e);
    }

    fn on_key_down(this: &Self, e: &KeyEventArgs) {
        if !e.handled() && this.key_down(e.key) {
            e.set_handled(true);
        }
        Self::parent_on_key_down(this, e);
    }
}

impl TileGallery {
    fn static_constructor() {
        InputElement::focusable_property().override_default_value::<TileGallery>(true);
        Layoutable::affects_measure::<TileGallery>(&[
            Self::tile_width_property().as_property(),
            Self::tile_height_property().as_property(),
            Self::columns_property().as_property(),
            Self::tile_spacing_property().as_property(),
        ]);
        Self::selected_index_property()
            .changed()
            .add_class_handler::<Self>(|this, _| {
                this.mark.invalidate_visual();
                PartsAutomationPeer::refresh(this);
            })
            .detach();
        TextElement::foreground_property()
            .changed()
            .add_class_handler::<Self>(|this, _| {
                this.invalidate_visual();
                this.mark.invalidate_visual();
            })
            .detach();
    }

    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self {
            base: Panel::construct(),
            mark: TileMark::new(),
            groups: RefCell::default(),
            places: RefCell::default(),
            titles: RefCell::default(),
            labels: Cell::default(),
            hovered: Cell::new(None),
            pressed: Cell::new(None),
            picked: Rc::new(HandlerList::new()),
            previewed: Rc::new(HandlerList::new()),
        }
    }

    pub fn new() -> Ref<Self> {
        let this = instantiate!(Self::construct());
        *this.mark.gallery.borrow_mut() = Some(this.downgrade());
        this.children().add(this.mark.clone());
        this
    }

    pub fn tile_width(&self) -> f64 {
        self.get_value(Self::tile_width_property())
    }

    pub fn set_tile_width(&self, value: f64) {
        self.set_value(Self::tile_width_property(), value);
    }

    pub fn tile_height(&self) -> f64 {
        self.get_value(Self::tile_height_property())
    }

    pub fn set_tile_height(&self, value: f64) {
        self.set_value(Self::tile_height_property(), value);
    }

    /// Gives the tiles a width and a height.
    pub fn set_tile_size(&self, width: f64, height: f64) {
        self.set_tile_width(width);
        self.set_tile_height(height);
    }

    pub fn columns(&self) -> i32 {
        self.get_value(Self::columns_property())
    }

    pub fn set_columns(&self, value: i32) {
        self.set_value(Self::columns_property(), value);
    }

    pub fn tile_spacing(&self) -> f64 {
        self.get_value(Self::tile_spacing_property())
    }

    pub fn set_tile_spacing(&self, value: f64) {
        self.set_value(Self::tile_spacing_property(), value);
    }

    pub fn selected_index(&self) -> i32 {
        self.get_value(Self::selected_index_property())
    }

    pub fn set_selected_index(&self, value: i32) {
        self.set_value(Self::selected_index_property(), value);
    }

    /// The tile that is chosen.
    pub fn selected(&self) -> Option<usize> {
        usize::try_from(self.selected_index()).ok()
    }

    pub fn set_selected(&self, value: Option<usize>) {
        self.set_selected_index(value.map_or(-1, |index| index as i32));
    }

    /// Where the names of the tiles are written. The room for them is added to the one of a tile.
    pub fn labels(&self) -> TileLabels {
        self.labels.get()
    }

    pub fn set_labels(&self, labels: TileLabels) {
        if self.labels.replace(labels) != labels {
            self.invalidate_measure();
            self.invalidate_visual();
        }
    }

    /// Replaces the tiles.
    pub fn set_groups(&self, groups: Vec<TileGroup>) {
        self.groups.replace(groups);
        self.preview(None);
        PartsAutomationPeer::refresh(self);
        self.invalidate_measure();
        self.invalidate_visual();
    }

    /// Replaces the tiles by ones without groups.
    pub fn set_tiles(&self, tiles: Vec<Tile>) {
        self.set_groups(vec![TileGroup { title: String::new(), tiles }]);
    }

    /// How many tiles there are.
    pub fn count(&self) -> usize {
        self.groups.borrow().iter().map(|group| group.tiles.len()).sum()
    }

    /// Calls a handler with the number of a tile that was clicked, or chosen with a key.
    pub fn picked(&self, handler: impl Fn(usize) + 'static) -> Subscription {
        subscribe(&self.picked, Rc::new(handler))
    }

    /// Calls a handler with the tile under the pointer, and with `None` when it leaves, for an
    /// editor that shows what the tile would do.
    pub fn previewed(&self, handler: impl Fn(Option<usize>) + 'static) -> Subscription {
        subscribe(&self.previewed, Rc::new(handler))
    }

    /// Where a tile is.
    pub fn place_of(&self, index: usize) -> Option<Rect> {
        self.places.borrow().get(index).map(|place| place.rect)
    }

    fn foreground(&self) -> Option<Rc<dyn IBrush>> {
        TextElement::get_foreground(self)
    }

    /// Gives every tile its place for a width, and returns the size of all of them.
    fn place(&self, width: f64) -> Size {
        let (mut tile, spacing) = (Size::new(self.tile_width(), self.tile_height()), self.tile_spacing());
        match self.labels.get() {
            TileLabels::None => {}
            TileLabels::Below(height) => tile.height += height,
            TileLabels::Beside(width) => tile.width += width,
        }
        let (step, row) = (tile.width + spacing, tile.height + spacing);
        let groups = self.groups.borrow();
        let columns = match usize::try_from(self.columns()) {
            Ok(columns @ 1..) => columns,
            _ if width.is_finite() => (((width + spacing) / step.max(1.0)).floor() as usize).max(1),
            _ => groups.iter().map(|group| group.tiles.len()).max().unwrap_or(1).clamp(1, 10),
        };
        let (mut places, mut titles, mut top, mut right) = (Vec::new(), Vec::new(), 0.0, 0.0_f64);
        for (group, content) in groups.iter().enumerate().filter(|(_, group)| !group.tiles.is_empty()) {
            if !content.title.is_empty() {
                titles.push((group, top));
                top += TITLE;
            }
            for index in 0..content.tiles.len() {
                let corner = Point::new((index % columns) as f64 * step, top + (index / columns) as f64 * row);
                let rect = Rect::new(corner.x, corner.y, tile.width, tile.height);
                right = right.max(rect.right());
                places.push(Place { group, tile: index, rect });
            }
            top += content.tiles.len().div_ceil(columns) as f64 * row;
        }
        *self.places.borrow_mut() = places;
        *self.titles.borrow_mut() = titles;
        Size::new(right, (top - spacing).max(0.0))
    }

    fn tile_at(&self, point: Point) -> Option<usize> {
        self.places.borrow().iter().position(|place| place.rect.contains(point))
    }

    fn name_of(&self, index: usize) -> Option<String> {
        let places = self.places.borrow();
        let place = places.get(index)?;
        Some(self.groups.borrow()[place.group].tiles[place.tile].name.clone())
    }

    /// Does what the pointer over a tile does: marks it, and says that it may be shown.
    pub fn preview(&self, index: Option<usize>) {
        if self.hovered.replace(index) == index {
            return;
        }
        self.mark.invalidate_visual();
        let name = index.and_then(|index| self.name_of(index)).filter(|name| !name.is_empty());
        ToolTip::set_tip(self, name.map(|name| Rc::new(name) as _));
        for (_, handler) in self.previewed.snapshot().iter() {
            handler(index);
        }
    }

    /// Chooses a tile as a click does.
    pub fn pick(&self, index: usize) {
        if index >= self.count() {
            return;
        }
        self.set_selected(Some(index));
        for (_, handler) in self.picked.snapshot().iter() {
            handler(index);
        }
    }

    fn key_down(&self, key: Key) -> bool {
        let count = self.count();
        if count == 0 {
            return false;
        }
        let at = self.hovered.get().or_else(|| self.selected());
        let to = match key {
            Key::Enter | Key::Space => {
                let Some(at) = self.hovered.get() else { return false };
                self.pick(at);
                return true;
            }
            Key::Home => 0,
            Key::End => count - 1,
            Key::Left => at.map_or(0, |at| at.saturating_sub(1)),
            Key::Right => at.map_or(0, |at| (at + 1).min(count - 1)),
            Key::Up | Key::Down => match at {
                Some(at) => match self.beside(at, key == Key::Down) {
                    Some(to) => to,
                    // The next control is reached from the first and the last row.
                    None => return false,
                },
                None => 0,
            },
            _ => return false,
        };
        self.preview(Some(to));
        if let Some(rect) = self.place_of(to) {
            self.bring_into_view_rect(rect);
        }
        true
    }

    /// The tile over or under another one.
    fn beside(&self, index: usize, below: bool) -> Option<usize> {
        let places = self.places.borrow();
        let from = places.get(index)?.rect;
        let is_beyond = |rect: &Rect| if below { rect.y > from.y } else { rect.y < from.y };
        let distance = |rect: &Rect| ((rect.y - from.y).abs(), (rect.x - from.x).abs());
        let others = places.iter().enumerate().filter(|(_, place)| is_beyond(&place.rect));
        others
            .min_by(|(_, one), (_, two)| distance(&one.rect).partial_cmp(&distance(&two.rect)).unwrap())
            .map(|(index, _)| index)
    }
}

/// Keeps a handler in a list until the subscription is dropped.
pub(crate) fn subscribe<T: ?Sized + 'static>(handlers: &Rc<HandlerList<T>>, handler: Rc<T>) -> Subscription {
    let handlers = Rc::clone(handlers);
    let token = handlers.add(handler);
    let disposable: Rc<dyn IDisposable> = Disposable::create(move || {
        handlers.remove(token);
    });
    disposable.into()
}

pub(crate) fn solid(color: Color) -> Rc<dyn IBrush> {
    Rc::new(ImmutableSolidColorBrush::new(color))
}

pub(crate) fn line(color: Color, thickness: f64) -> Rc<dyn IPen> {
    let brush: Rc<dyn IImmutableBrush> = Rc::new(ImmutableSolidColorBrush::new(color));
    Rc::new(ImmutablePen::new(Some(brush), thickness, None, PenLineCap::Flat, PenLineJoin::Miter, 10.0))
}

fn title(text: &str, control: &Control, foreground: &Option<Rc<dyn IBrush>>) -> FormattedText {
    let family: FontFamily = TextElement::get_font_family(control);
    let typeface = Typeface::with_style(family, FontStyle::Normal, FontWeight::SemiBold, FontStretch::Normal);
    let size = TextElement::get_font_size(control) - 1.0;
    FormattedText::new(text, Locale::UNKNOWN, FlowDirection::LeftToRight, typeface, size, foreground.clone())
}

fn label(
    text: &str,
    control: &Control,
    foreground: &Option<Rc<dyn IBrush>>,
    room: Size,
    alignment: TextAlignment,
) -> FormattedText {
    let typeface = Typeface::from(TextElement::get_font_family(control));
    let size = TextElement::get_font_size(control) - 2.0;
    let text =
        FormattedText::new(text, Locale::UNKNOWN, FlowDirection::LeftToRight, typeface, size, foreground.clone());
    text.set_max_text_width(room.width.max(1.0));
    text.set_max_text_height(room.height.max(1.0));
    text.set_text_alignment(alignment);
    text.set_trimming(<dyn TextTrimming>::character_ellipsis());
    text
}

/// Shows which tile is under the pointer and which one is chosen.
#[repr(C)]
pub struct TileMark {
    base: Control,
    gallery: RefCell<Option<WeakRef<TileGallery>>>,
}

ferro_class!(TileMark: Control);
ferroui_base::ferro_class_info!(TileMark { new: TileMark::new });
ferro_impl_classes!(TileMark: StyledElementImpl, InteractiveImpl, ControlImpl, LayoutableImpl, FerroObjectImpl);
ferro_impl_classes!(TileMark: InputElementImpl);

impl VisualImpl for TileMark {
    fn render(this: &Self, context: &mut DrawingContext) {
        let Some(gallery) = this.gallery.borrow().as_ref().and_then(WeakRef::upgrade) else { return };
        let accent = Color::from_rgb(0x2B, 0x7C, 0xD3);
        let mut frame = |index: Option<usize>, color: Color, thickness: f64| {
            let Some(rect) = index.and_then(|index| gallery.place_of(index)) else { return };
            let pen = line(color, thickness);
            context.draw_rectangle(None, Some(&pen), rect.inflate(-thickness / 2.0), 2.0, 2.0, &Default::default());
        };
        frame(gallery.selected(), accent, 2.0);
        frame(gallery.hovered.get(), Color::from_rgb(0xF2, 0x94, 0x36), 2.0);
    }
}

impl TileMark {
    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self { base: Control::construct(), gallery: RefCell::default() }
    }

    pub fn new() -> Ref<Self> {
        let this = instantiate!(Self::construct());
        this.set_is_hit_test_visible(false);
        this
    }
}

/// One picture of a tile by itself, for a gallery that is made of controls, such as the one of a
/// ribbon.
#[repr(C)]
pub struct TileView {
    base: Control,
    draw: RefCell<Option<DrawTile>>,
}

ferro_class!(TileView: Control);
ferroui_base::ferro_class_info!(TileView { new: TileView::new, markup: { namespace: "FerroUI.Controls" } });
ferro_impl_classes!(
    TileView: FerroObjectImpl, StyledElementImpl, LayoutableImpl, InteractiveImpl, InputElementImpl, ControlImpl
);

impl VisualImpl for TileView {
    fn render(this: &Self, context: &mut DrawingContext) {
        let draw = this.draw.borrow().clone();
        if let Some(draw) = draw {
            draw(context, Rect::from_size(this.bounds().size()));
        }
    }
}

impl TileView {
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self { base: Control::construct(), draw: RefCell::new(None) }
    }

    pub fn new() -> Ref<Self> {
        let this = instantiate!(Self::construct());
        // The pictures of documents are mostly larger than a tile.
        RenderOptions::set_bitmap_interpolation_mode::<Visual>(&this, BitmapInterpolationMode::MediumQuality);
        this
    }

    /// The picture of a tile in this size.
    pub fn of(draw: DrawTile, width: f64, height: f64) -> Ref<Self> {
        let view = Self::new();
        view.set_width(width);
        view.set_height(height);
        view.set_draw(Some(draw));
        view
    }

    pub fn set_draw(&self, draw: Option<DrawTile>) {
        *self.draw.borrow_mut() = draw;
        self.invalidate_visual();
    }
}
