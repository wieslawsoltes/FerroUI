//! The slides as small pictures: the list beside the slide that is edited, and the sorter. Only the
//! slides that are seen have controls, so a presentation with a thousand slides scrolls like one
//! with ten.

use crate::canvas::{brush, pen, platform_keys};
use crate::clipboard::{keep, paste, PasteOption};
use crate::session::{PresentationSession, SessionChange};
use crate::slide_view::SlideView;
use ferroui_base::input::{
    InputElement, InputElementImpl, InputElementImplExt, Key, KeyEventArgs, KeyGesture, KeyModifiers,
    PointerCaptureLostEventArgs, PointerEventArgs, PointerPressedEventArgs, PointerReleasedEventArgs,
    PointerUpdateKind,
};
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::LayoutableImpl;
use ferroui_base::media::{
    DrawingContext, FlowDirection, FontStretch, FontStyle, FontWeight, FormattedText, IBrush, Typeface,
};
use ferroui_base::reactive::Subscription;
use ferroui_base::threading::{DispatcherPriority, DispatcherTimer};
use ferroui_base::utilities::Locale;
use ferroui_base::{
    ferro_class, ferro_impl_classes, ferro_properties, instantiate, FerroObjectImpl, FerroObjectImplExt, FerroProperty,
    FerroPropertyChangedEventArgs, Point, Rect, Ref, Size, StyledElementImpl, StyledProperty, Thickness, Visual,
    VisualImpl, VisualImplExt, VisualTreeAttachmentEventArgs,
};
use ferroui_controls::automation::peers::AutomationPeer;
use ferroui_controls::documents::TextElement;
use ferroui_controls::primitives::{
    TemplateAppliedEventArgs, TemplatedControl, TemplatedControlImpl, TemplatedControlImplExt,
};
use ferroui_controls::{Control, ControlImpl, Panel, PanelImpl, ScrollViewer};
use ferroui_openxml::SmallStr;
use ferroui_presentation::edit::Editor;
use ferroui_presentation::model::SheetRef;
use rustc_hash::FxBuildHasher;
use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::hash::BuildHasher;
use std::rc::Rc;
use std::time::Duration;

/// The room for the number of a slide beside it.
const NUMBERS: f64 = 30.0;
const GAP: f64 = 12.0;
const HEADER: f64 = 28.0;
/// The room below a slide of the sorter.
const FOOT: f64 = 24.0;
const ACCENT: u32 = 0xFF2B_7CD3;
/// How long after a change the small pictures follow it.
const DELAY: Duration = Duration::from_millis(180);

/// What an entry of the list is, in a form that stays the same when slides move.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Identity {
    Slide(u32),
    Master(usize),
    Layout(usize, usize),
    Section(SmallStr),
}

impl Identity {
    fn key(&self) -> u64 {
        match self {
            Self::Slide(id) => u64::from(*id),
            Self::Master(master) => 1 << 40 | *master as u64,
            Self::Layout(master, layout) => 2 << 40 | (*master as u64) << 20 | *layout as u64,
            Self::Section(id) => 3 << 40 | FxBuildHasher.hash_one(&**id) >> 32,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Entry {
    identity: Identity,
    /// The sheet, or the number of a section.
    view: Result<SheetRef, usize>,
    rect: Rect,
}

/// How a slide is shown in the list.
#[derive(Clone, Debug, Default, PartialEq)]
struct ItemLook {
    number: String,
    is_selected: bool,
    is_shown: bool,
    is_left_out: bool,
    is_animated: bool,
    /// The number is beside the slide, not below it.
    is_beside: bool,
}

/// A slide of a [`SlideList`].
#[repr(C)]
pub struct SlideListItem {
    base: Control,
    slide: Ref<SlideView>,
    look: RefCell<ItemLook>,
    is_hovered: Cell<bool>,
    /// It was given to another slide, whose picture it does not show yet.
    is_behind: Cell<bool>,
}

ferro_class!(SlideListItem: Control);
ferroui_base::ferro_class_info!(SlideListItem { new: SlideListItem::new });
ferro_impl_classes!(SlideListItem: StyledElementImpl, InteractiveImpl, FerroObjectImpl, ControlImpl);

impl InputElementImpl for SlideListItem {
    fn on_pointer_entered(this: &Self, e: &PointerEventArgs) {
        this.is_hovered.set(true);
        this.invalidate_visual();
        Self::parent_on_pointer_entered(this, e);
    }

    fn on_pointer_exited(this: &Self, e: &PointerEventArgs) {
        this.is_hovered.set(false);
        this.invalidate_visual();
        Self::parent_on_pointer_exited(this, e);
    }
}

impl LayoutableImpl for SlideListItem {
    fn measure_override(this: &Self, available: Size) -> Size {
        this.slide.measure(this.picture(available).size());
        available
    }

    fn arrange_override(this: &Self, final_size: Size) -> Size {
        this.slide.arrange(this.picture(final_size));
        final_size
    }
}

impl VisualImpl for SlideListItem {
    fn render(this: &Self, context: &mut DrawingContext) {
        let look = this.look.borrow();
        let size = this.bounds().size();
        let clear: Rc<dyn IBrush> = brush(0x00FF_FFFF);
        context.draw_rectangle(Some(&clear), None, Rect::from_size(size), 0.0, 0.0, &Default::default());
        let picture = this.picture(size);
        let (color, width) = match (look.is_selected, this.is_hovered.get()) {
            (true, _) => (ACCENT, 2.0),
            (false, true) => (0x802B_7CD3, 2.0),
            _ => (0x5080_8080, 1.0),
        };
        let edge = pen(color, width);
        let around = picture.inflate(width / 2.0 + if width > 1.0 { 1.0 } else { 0.0 });
        context.draw_rectangle(None, Some(&edge), around, 3.0, 3.0, &Default::default());

        let foreground = TextElement::get_foreground(this);
        let weight = if look.is_shown { FontWeight::Bold } else { FontWeight::Normal };
        let typeface = with_weight(weight);
        let number =
            FormattedText::new(&look.number, Locale::UNKNOWN, FlowDirection::LeftToRight, typeface, 12.0, foreground);
        let (width, height) = (number.width(), number.height());
        let place = match look.is_beside {
            true => Point::new(NUMBERS - 8.0 - width, picture.y),
            false => Point::new(picture.right() - width, picture.bottom() + 5.0),
        };
        context.draw_text(&number, place);
        let middle = Point::new(place.x + width / 2.0, place.y + height / 2.0);
        if look.is_left_out {
            let line = pen(0xFFC0_3030, 1.25);
            let (dx, dy) = (width / 2.0 + 2.0, height / 2.0);
            context.draw_line(
                &line,
                Point::new(middle.x - dx, middle.y + dy),
                Point::new(middle.x + dx, middle.y - dy),
            );
        }
        if look.is_animated {
            let center = match look.is_beside {
                true => Point::new(middle.x, place.y + height + 9.0),
                false => Point::new(picture.x + 7.0, middle.y),
            };
            draw_star(context, center, 5.0);
        }
    }
}

fn with_weight(weight: FontWeight) -> Typeface {
    let normal = Typeface::default_typeface();
    Typeface::with_style(normal.font_family().clone(), FontStyle::Normal, weight, FontStretch::Normal)
}

/// The star of a slide that has a transition or animations.
fn draw_star(context: &mut DrawingContext, center: Point, radius: f64) {
    let line = pen(0xFFE0_9A20, 1.25);
    let corner = |index: usize| {
        let angle = std::f64::consts::PI * (0.8 * index as f64 - 0.5);
        Point::new(center.x + radius * angle.cos(), center.y + radius * angle.sin())
    };
    for index in 0..5 {
        context.draw_line(&line, corner(index), corner(index + 1));
    }
}

impl SlideListItem {
    fn static_constructor() {
        Visual::affects_render::<Self>(&[TextElement::foreground_property().as_property()]);
    }

    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self {
            base: Control::construct(),
            slide: SlideView::new(),
            look: RefCell::default(),
            is_hovered: Cell::new(false),
            is_behind: Cell::new(true),
        }
    }

    pub fn new() -> Ref<Self> {
        let this = instantiate!(Self::construct());
        this.slide.set_is_hit_test_visible(false);
        // A list that scrolls draws the same slides over and over.
        this.slide.set_is_cached(true);
        this.visual_children().add(this.slide.clone().upcast());
        this.logical_children().add(this.slide.clone().upcast());
        this
    }

    /// The small picture of the slide.
    pub fn slide(&self) -> &Ref<SlideView> {
        &self.slide
    }

    fn picture(&self, size: Size) -> Rect {
        if self.look.borrow().is_beside {
            Rect::new(NUMBERS, 3.0, (size.width - NUMBERS - 3.0).max(0.0), (size.height - 6.0).max(0.0))
        } else {
            Rect::new(3.0, 3.0, (size.width - 6.0).max(0.0), (size.height - FOOT - 3.0).max(0.0))
        }
    }

    fn set_look(&self, look: ItemLook) {
        let is_other = *self.look.borrow() != look;
        if is_other {
            let is_moved = self.look.borrow().is_beside != look.is_beside;
            self.slide.set_opacity(if look.is_left_out { 0.5 } else { 1.0 });
            *self.look.borrow_mut() = look;
            self.invalidate_visual();
            if is_moved {
                self.invalidate_measure();
            }
        }
    }
}

/// The name of a section above its slides.
#[repr(C)]
pub struct SlideSectionHeader {
    base: Control,
    name: RefCell<String>,
    count: Cell<usize>,
    is_collapsed: Cell<bool>,
}

ferro_class!(SlideSectionHeader: Control);
ferroui_base::ferro_class_info!(SlideSectionHeader { new: SlideSectionHeader::new });
ferro_impl_classes!(SlideSectionHeader: StyledElementImpl, InteractiveImpl, FerroObjectImpl, ControlImpl);
ferro_impl_classes!(SlideSectionHeader: InputElementImpl);

impl LayoutableImpl for SlideSectionHeader {
    fn measure_override(_this: &Self, available: Size) -> Size {
        available
    }
}

impl VisualImpl for SlideSectionHeader {
    fn render(this: &Self, context: &mut DrawingContext) {
        let size = this.bounds().size();
        let back: Rc<dyn IBrush> = brush(0x1480_8080);
        context.draw_rectangle(Some(&back), None, Rect::from_size(size).deflate(2.0), 3.0, 3.0, &Default::default());
        let middle = size.height / 2.0;
        let line = pen(0xFF80_8080, 1.5);
        let corners = match this.is_collapsed.get() {
            true => [Point::new(11.0, middle - 4.0), Point::new(15.0, middle), Point::new(11.0, middle + 4.0)],
            false => [Point::new(9.0, middle - 2.0), Point::new(13.0, middle + 2.0), Point::new(17.0, middle - 2.0)],
        };
        context.draw_line(&line, corners[0], corners[1]);
        context.draw_line(&line, corners[1], corners[2]);
        let name = this.name.borrow();
        let text = if this.is_collapsed.get() { format!("{name} ({})", this.count.get()) } else { name.clone() };
        let typeface = with_weight(FontWeight::SemiBold);
        let foreground = TextElement::get_foreground(this);
        let text = FormattedText::new(&text, Locale::UNKNOWN, FlowDirection::LeftToRight, typeface, 12.0, foreground);
        text.set_max_text_width((size.width - 32.0).max(1.0));
        text.set_max_line_count(1);
        let height = text.height();
        context.draw_text(&text, Point::new(24.0, middle - height / 2.0));
    }
}

impl SlideSectionHeader {
    fn static_constructor() {
        Visual::affects_render::<Self>(&[TextElement::foreground_property().as_property()]);
    }

    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self {
            base: Control::construct(),
            name: RefCell::default(),
            count: Cell::new(0),
            is_collapsed: Cell::new(false),
        }
    }

    pub fn new() -> Ref<Self> {
        instantiate!(Self::construct())
    }

    fn set_look(&self, name: &str, count: usize, is_collapsed: bool) {
        let is_same = *self.name.borrow() == name;
        if !is_same || self.count.get() != count || self.is_collapsed.get() != is_collapsed {
            name.clone_into(&mut self.name.borrow_mut());
            self.count.set(count);
            self.is_collapsed.set(is_collapsed);
            self.invalidate_visual();
        }
    }
}

enum ListDrag {
    None,
    /// A press that is not a drag yet: where, which slide, and whether the other slides that are
    /// selected stay so until the button is released.
    Press {
        from: Point,
        slide: usize,
        keeps: bool,
    },
    /// The selected slides are moved in front of another one.
    Move {
        to: usize,
    },
}

/// What something of the list is asked for.
pub(crate) enum ListTarget {
    /// A slide or the space between slides, which has the menu of the selected ones.
    Slides,
    Section(usize),
    Masters,
}

type MenuHandler = Rc<dyn Fn(ListTarget, Point)>;

/// The part of a [`SlideList`] that scrolls.
#[repr(C)]
pub struct SlideListPanel {
    base: Panel,
    session: RefCell<Option<Rc<PresentationSession>>>,
    changes: RefCell<Option<Subscription>>,
    viewport_changes: RefCell<Option<Subscription>>,
    timer: RefCell<Option<Subscription>>,
    is_sorter: Cell<bool>,
    /// A click opens a slide, and the slides stay as they are.
    is_chooser: Cell<bool>,
    item_width: Cell<f64>,
    viewport: Cell<Rect>,
    entries: RefCell<Vec<Entry>>,
    items: RefCell<Vec<(Identity, Ref<SlideListItem>)>>,
    headers: RefCell<Vec<(Identity, Ref<SlideSectionHeader>)>>,
    collapsed: RefCell<HashSet<SmallStr>>,
    /// The end of the selection that stays with Shift.
    anchor: Cell<usize>,
    drag: RefCell<ListDrag>,
    /// Pictures of slides that may be seen soon are being made.
    is_showing: Cell<bool>,
    /// The line where dragged slides go.
    line: Ref<SlideDropLine>,
    menu_handler: RefCell<Option<MenuHandler>>,
    open_handler: RefCell<Option<Rc<dyn Fn()>>>,
}

ferro_class!(SlideListPanel: Panel);
ferroui_base::ferro_class_info!(SlideListPanel { new: SlideListPanel::new });
ferro_impl_classes!(SlideListPanel: StyledElementImpl, InteractiveImpl, PanelImpl, FerroObjectImpl);

#[ferroui_base::ferro_override]
impl ControlImpl for SlideListPanel {
    fn on_create_automation_peer(this: &Self) -> Ref<AutomationPeer> {
        crate::automation::list_peer(this)
    }
}

impl VisualImpl for SlideListPanel {
    fn render(this: &Self, context: &mut DrawingContext) {
        let clear: Rc<dyn IBrush> = brush(0x00FF_FFFF);
        let bounds = Rect::from_size(this.bounds().size());
        context.draw_rectangle(Some(&clear), None, bounds, 0.0, 0.0, &Default::default());
    }

    fn on_attached_to_visual_tree(this: &Self, e: &VisualTreeAttachmentEventArgs) {
        Self::parent_on_attached_to_visual_tree(this, e);
        let weak = this.to_ref().downgrade();
        let subscription = this.effective_viewport_changed(move |args| {
            if let Some(this) = weak.upgrade() {
                let viewport = args.effective_viewport();
                if this.viewport.replace(viewport) != viewport {
                    this.invalidate_measure();
                }
            }
        });
        *this.viewport_changes.borrow_mut() = Some(subscription);
    }

    fn on_detached_from_visual_tree(this: &Self, e: &VisualTreeAttachmentEventArgs) {
        Self::parent_on_detached_from_visual_tree(this, e);
        *this.viewport_changes.borrow_mut() = None;
        *this.timer.borrow_mut() = None;
    }
}

impl LayoutableImpl for SlideListPanel {
    fn measure_override(this: &Self, available: Size) -> Size {
        let width = if available.width.is_finite() { available.width } else { this.viewport.get().width.max(160.0) };
        let height = this.place_entries(width);
        this.realize();
        let entries = this.entries.borrow();
        for (identity, item) in this.items.borrow().iter() {
            if let Some(entry) = entries.iter().find(|entry| entry.identity == *identity) {
                item.measure(entry.rect.size());
            }
        }
        for (identity, header) in this.headers.borrow().iter() {
            if let Some(entry) = entries.iter().find(|entry| entry.identity == *identity) {
                header.measure(entry.rect.size());
            }
        }
        this.line.measure(Size::new(width, height));
        Size::new(width, height)
    }

    fn arrange_override(this: &Self, final_size: Size) -> Size {
        let entries = this.entries.borrow();
        for (identity, item) in this.items.borrow().iter() {
            if let Some(entry) = entries.iter().find(|entry| entry.identity == *identity) {
                item.arrange(entry.rect);
            }
        }
        for (identity, header) in this.headers.borrow().iter() {
            if let Some(entry) = entries.iter().find(|entry| entry.identity == *identity) {
                header.arrange(entry.rect);
            }
        }
        this.line.arrange(Rect::from_size(final_size));
        drop(entries);
        crate::automation::refresh(this);
        final_size
    }
}

impl InputElementImpl for SlideListPanel {
    fn on_pointer_pressed(this: &Self, e: &PointerPressedEventArgs) {
        this.focus();
        let at = e.get_position(Some(this));
        match e.get_current_point(Some(this)).properties.pointer_update_kind {
            PointerUpdateKind::LeftButtonPressed => {
                this.press(at, e.click_count(), e.key_modifiers());
                e.pointer().capture(Some(&this.to_ref().upcast()));
                e.set_handled(true);
            }
            PointerUpdateKind::RightButtonPressed => {
                this.press_right(at);
                e.set_handled(true);
            }
            _ => {}
        }
        Self::parent_on_pointer_pressed(this, e);
    }

    fn on_pointer_moved(this: &Self, e: &PointerEventArgs) {
        this.drag_to(e.get_position(Some(this)));
        Self::parent_on_pointer_moved(this, e);
    }

    fn on_pointer_released(this: &Self, e: &PointerReleasedEventArgs) {
        this.release(e.key_modifiers());
        e.pointer().capture(None);
        Self::parent_on_pointer_released(this, e);
    }

    fn on_pointer_capture_lost(this: &Self, e: &PointerCaptureLostEventArgs) {
        *this.drag.borrow_mut() = ListDrag::None;
        this.line.set_place(None);
        Self::parent_on_pointer_capture_lost(this, e);
    }

    fn on_key_down(this: &Self, e: &KeyEventArgs) {
        if !e.handled() && this.key_down(e) {
            e.set_handled(true);
        }
        Self::parent_on_key_down(this, e);
    }
}

impl SlideListPanel {
    fn static_constructor() {
        InputElement::focusable_property().override_default_value::<SlideListPanel>(true);
    }

    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self {
            base: Panel::construct(),
            session: RefCell::default(),
            changes: RefCell::default(),
            viewport_changes: RefCell::default(),
            timer: RefCell::default(),
            is_sorter: Cell::new(false),
            is_chooser: Cell::new(false),
            item_width: Cell::new(220.0),
            viewport: Cell::default(),
            entries: RefCell::default(),
            items: RefCell::default(),
            headers: RefCell::default(),
            collapsed: RefCell::default(),
            anchor: Cell::new(0),
            drag: RefCell::new(ListDrag::None),
            is_showing: Cell::new(false),
            line: SlideDropLine::new(),
            menu_handler: RefCell::default(),
            open_handler: RefCell::default(),
        }
    }

    pub fn new() -> Ref<Self> {
        let this = instantiate!(Self::construct());
        this.line.set_z_index(1);
        this.children().add(this.line.clone());
        this
    }

    fn set_session(&self, session: Option<&Rc<PresentationSession>>) {
        *self.changes.borrow_mut() = None;
        *self.session.borrow_mut() = session.cloned();
        if let Some(session) = session {
            let weak = self.to_ref().downgrade();
            *self.changes.borrow_mut() = Some(session.changed(move |change| {
                if let Some(this) = weak.upgrade() {
                    this.on_changed(change);
                }
            }));
        }
        self.collapsed.borrow_mut().clear();
        self.invalidate_measure();
    }

    pub(crate) fn session(&self) -> Option<Rc<PresentationSession>> {
        self.session.borrow().clone()
    }

    fn on_changed(&self, change: SessionChange) {
        if change.reset {
            self.collapsed.borrow_mut().clear();
            self.anchor.set(0);
        }
        if change.reset || change.view || change.document && self.is_other_order() {
            self.invalidate_measure();
        } else if change.document {
            self.update_later();
        }
        if change.slides || change.view {
            self.update_looks();
        }
        if change.view {
            self.show_current();
        }
    }

    /// Whether slides were added, removed or moved since the last layout.
    fn is_other_order(&self) -> bool {
        let Some(session) = self.session() else { return true };
        let listed = session.read(|editor| self.listed(editor));
        let entries = self.entries.borrow();
        listed.len() != entries.len()
            || listed
                .iter()
                .zip(&*entries)
                .any(|((identity, view), entry)| *identity != entry.identity || *view != entry.view)
    }

    /// The small pictures follow a change a moment later, and not while something is dragged.
    fn update_later(&self) {
        if self.timer.borrow().is_some() {
            return;
        }
        let weak = self.to_ref().downgrade();
        let timer = DispatcherTimer::run(
            move || {
                let Some(this) = weak.upgrade() else { return false };
                let is_busy = this.session().is_some_and(|session| session.read(Editor::is_in_gesture));
                if !is_busy {
                    *this.timer.borrow_mut() = None;
                    this.update_pictures();
                }
                is_busy
            },
            DELAY,
            DispatcherPriority::BACKGROUND,
        );
        *self.timer.borrow_mut() = Some(timer);
    }

    /// What the list has now, without the places. Slides of a section that is closed are not here.
    fn listed(&self, editor: &Editor) -> Vec<(Identity, Result<SheetRef, usize>)> {
        let document = editor.document();
        if let SheetRef::Master(_) | SheetRef::Layout(..) = editor.view() {
            let identity = |view| match view {
                SheetRef::Layout(master, layout) => Identity::Layout(master, layout),
                SheetRef::Master(master) => Identity::Master(master),
                _ => Identity::Master(usize::MAX),
            };
            return document.master_views().into_iter().map(|view| (identity(view), Ok(view))).collect();
        }
        let is_notes = matches!(editor.view(), SheetRef::Notes(_));
        let view = |index| if is_notes { SheetRef::Notes(index) } else { SheetRef::Slide(index) };
        let slide = |index| (Identity::Slide(document.slide_id(index).unwrap_or_default()), Ok(view(index)));
        let sections = document.sections();
        if sections.is_empty() {
            return (0..document.slide_count()).map(slide).collect();
        }
        let collapsed = self.collapsed.borrow();
        let mut listed = Vec::with_capacity(document.slide_count() + sections.len());
        for (number, section) in sections.iter().enumerate() {
            listed.push((Identity::Section(section.id.clone()), Err(number)));
            if !collapsed.contains(&section.id) {
                listed.extend(section.slides.iter().filter_map(|id| document.index_of(*id)).map(slide));
            }
        }
        listed
    }

    /// Gives every entry its place. Returns the height of all of them.
    fn place_entries(&self, width: f64) -> f64 {
        let Some(session) = self.session() else {
            self.entries.borrow_mut().clear();
            return 0.0;
        };
        let (listed, size) = session.read(|editor| {
            // A page with notes can be shown beside the slides, which keep their form.
            let listed = self.listed(editor);
            let first = listed.iter().find_map(|(_, view)| view.as_ref().ok().copied());
            let size = editor.document().sheet_size(first.unwrap_or(SheetRef::Slide(0)));
            (listed, size)
        });
        let ratio = size.1 as f64 / (size.0 as f64).max(1.0);
        let mut entries = Vec::with_capacity(listed.len());
        let (mut x, mut y) = (0.0, GAP / 2.0);
        if self.is_sorter.get() {
            let item = self.item_width.get().min((width - 2.0 * GAP).max(60.0));
            let columns = (((width - GAP) / (item + GAP)).floor() as usize).max(1);
            let height = ((item - 6.0) * ratio).round() + FOOT + 3.0;
            let mut column = 0;
            for (identity, view) in listed {
                if view.is_err() {
                    if column > 0 {
                        y += height + GAP;
                    }
                    column = 0;
                    entries.push(Entry { identity, view, rect: Rect::new(GAP, y, width - 2.0 * GAP, HEADER) });
                    y += HEADER + GAP / 2.0;
                    continue;
                }
                if column == columns {
                    column = 0;
                    y += height + GAP;
                }
                x = GAP + column as f64 * (item + GAP);
                entries.push(Entry { identity, view, rect: Rect::new(x, y, item, height) });
                column += 1;
            }
            if column > 0 {
                y += height + GAP;
            }
        } else {
            for (identity, view) in listed {
                x = 0.0;
                let rect = match view {
                    Err(_) => Rect::new(4.0, y, width - 12.0, HEADER),
                    Ok(view) => {
                        // The layouts of a master are smaller and to the right.
                        let (before, item) = match view {
                            SheetRef::Layout(..) => (18.0, width - GAP - 18.0),
                            _ => (x, width - GAP),
                        };
                        let picture = (item - NUMBERS - 3.0).max(20.0);
                        Rect::new(before, y, item, (picture * ratio).round() + 6.0)
                    }
                };
                y += rect.height + if view.is_err() { 4.0 } else { GAP - 4.0 };
                entries.push(Entry { identity, view, rect });
            }
        }
        let _ = x;
        *self.entries.borrow_mut() = entries;
        y + GAP / 2.0
    }

    /// Gives the entries that are seen a control, and takes it from the others.
    fn realize(&self) {
        let viewport = self.viewport.get();
        // Half a page more, so that a scroll finds its slides ready.
        let seen = viewport.inflate_thickness(Thickness::new(0.0, viewport.height / 2.0, 0.0, viewport.height / 2.0));
        let entries = self.entries.borrow();
        let is_seen = |identity: &Identity| {
            entries.iter().find(|entry| entry.identity == *identity).is_some_and(|entry| entry.rect.intersects(seen))
        };
        let children = self.children();
        let (kept, mut free): (Vec<_>, Vec<_>) =
            self.items.take().into_iter().partition(|(identity, _)| is_seen(identity));
        let mut items = kept;
        let (kept, mut free_headers): (Vec<_>, Vec<_>) =
            self.headers.take().into_iter().partition(|(identity, _)| is_seen(identity));
        let mut headers = kept;
        for entry in entries.iter().filter(|entry| entry.rect.intersects(seen)) {
            if entry.view.is_ok() && !items.iter().any(|(identity, _)| *identity == entry.identity) {
                let item = free.pop().map(|(_, item)| item).unwrap_or_else(|| {
                    let item = SlideListItem::new();
                    children.add(item.clone());
                    item
                });
                item.is_behind.set(true);
                items.push((entry.identity.clone(), item));
            } else if entry.view.is_err() && !headers.iter().any(|(identity, _)| *identity == entry.identity) {
                let header = free_headers.pop().map(|(_, header)| header).unwrap_or_else(|| {
                    let header = SlideSectionHeader::new();
                    children.add(header.clone());
                    header
                });
                headers.push((entry.identity.clone(), header));
            }
        }
        for (_, item) in free {
            children.remove(item);
        }
        for (_, header) in free_headers {
            children.remove(header);
        }
        drop(entries);
        *self.items.borrow_mut() = items;
        *self.headers.borrow_mut() = headers;
        // The slides that are seen have their pictures at once, and those that may be seen soon get
        // them one after another, so that no frame of a scroll has to wait for a whole row.
        self.show_pictures(|item, rect| !item.is_behind.get() || rect.intersects(viewport));
        self.show_rest_later();
    }

    /// Shows the slides of some of the items.
    fn show_pictures(&self, is_due: impl Fn(&SlideListItem, Rect) -> bool) {
        let Some(session) = self.session() else { return };
        let entries = self.entries.borrow();
        for (identity, item) in self.items.borrow().iter() {
            let Some(entry) = entries.iter().find(|entry| entry.identity == *identity) else { continue };
            if let (Ok(view), true) = (entry.view, is_due(item, entry.rect)) {
                item.is_behind.set(false);
                item.slide.show_sheet(&session, view);
            }
        }
        drop(entries);
        self.update_looks();
    }

    /// Shows a slide that has no picture yet, and then the next one, when nothing else is to be done.
    fn show_rest_later(&self) {
        let is_behind = self.items.borrow().iter().any(|(_, item)| item.is_behind.get());
        if !is_behind || self.is_showing.replace(true) {
            return;
        }
        let weak = self.to_ref().downgrade();
        ferroui_base::threading::Dispatcher::ui_thread().post_local(
            move || {
                let Some(this) = weak.upgrade() else { return };
                this.is_showing.set(false);
                let next = this.items.borrow().iter().map(|(_, item)| item).find(|item| item.is_behind.get()).cloned();
                if let Some(next) = next {
                    this.show_pictures(|item, _| std::ptr::eq(item, &*next));
                    this.show_rest_later();
                }
            },
            DispatcherPriority::BACKGROUND,
        );
    }

    fn view_of(&self, identity: &Identity) -> Option<Result<SheetRef, usize>> {
        self.entries.borrow().iter().find(|entry| entry.identity == *identity).map(|entry| entry.view)
    }

    fn update_pictures(&self) {
        self.show_pictures(|_, _| true);
    }

    /// Updates what is drawn around the pictures.
    fn update_looks(&self) {
        let Some(session) = self.session() else { return };
        let is_beside = !self.is_sorter.get();
        session.read(|editor| {
            let document = editor.document();
            let first_number = document.first_number();
            for (identity, item) in self.items.borrow().iter() {
                let Some(Ok(view)) = self.view_of(identity) else { continue };
                let is_shown = editor.view() == view;
                let look = match view {
                    SheetRef::Slide(index) | SheetRef::Notes(index) if index < document.slide_count() => {
                        let sheet = document.slide(index);
                        ItemLook {
                            number: (first_number + index as i32).to_string(),
                            is_selected: editor.selected_slides().contains(&index),
                            is_shown,
                            is_left_out: sheet.is_hidden(),
                            is_animated: sheet.is_animated(),
                            is_beside,
                        }
                    }
                    SheetRef::Master(index) => ItemLook {
                        number: (index + 1).to_string(),
                        is_selected: is_shown,
                        is_shown,
                        is_beside,
                        ..ItemLook::default()
                    },
                    _ => ItemLook { is_selected: is_shown, is_shown, is_beside, ..ItemLook::default() },
                };
                item.set_look(look);
            }
            let sections = document.sections();
            let collapsed = self.collapsed.borrow();
            for (identity, header) in self.headers.borrow().iter() {
                let Some(Err(number)) = self.view_of(identity) else { continue };
                let Some(section) = sections.get(number) else { continue };
                header.set_look(&section.name, section.slides.len(), collapsed.contains(&section.id));
            }
        });
        crate::automation::refresh(self);
    }

    /// Scrolls to the slide that is edited.
    fn show_current(&self) {
        let Some(view) = self.session().map(|session| session.read(|editor| editor.view())) else { return };
        // An entry that is new has no place before the next layout.
        let weak = self.to_ref().downgrade();
        ferroui_base::threading::Dispatcher::ui_thread().post_local(
            move || {
                let Some(this) = weak.upgrade() else { return };
                let rect = this.entries.borrow().iter().find(|entry| entry.view == Ok(view)).map(|entry| entry.rect);
                if let Some(rect) = rect {
                    this.bring_into_view_rect(rect.inflate_thickness(Thickness::new(0.0, GAP, 0.0, GAP)));
                }
            },
            DispatcherPriority::BACKGROUND,
        );
    }

    fn entry_at(&self, at: Point) -> Option<Entry> {
        self.entries.borrow().iter().find(|entry| entry.rect.contains(at)).cloned()
    }

    /// Everything in the list with a key that stays the same, for the automation.
    #[allow(clippy::type_complexity)]
    pub(crate) fn places(&self) -> Vec<(u64, Result<SheetRef, usize>, Rect)> {
        let entries = self.entries.borrow();
        entries.iter().map(|entry| (entry.identity.key(), entry.view, entry.rect)).collect()
    }

    /// The slides of the list in its order.
    fn slides(&self) -> Vec<(usize, Rect)> {
        let entries = self.entries.borrow();
        entries
            .iter()
            .filter_map(|entry| match entry.view {
                Ok(SheetRef::Slide(index) | SheetRef::Notes(index)) => Some((index, entry.rect)),
                _ => None,
            })
            .collect()
    }

    /// Where a slide is in the list, when its section is open.
    pub fn place_of(&self, slide: usize) -> Option<Rect> {
        self.slides().into_iter().find(|(index, _)| *index == slide).map(|(_, rect)| rect)
    }

    /// The slides that have a control now.
    pub fn seen(&self) -> Vec<usize> {
        let items = self.items.borrow();
        let index = |identity| match self.view_of(identity) {
            Some(Ok(SheetRef::Slide(index) | SheetRef::Notes(index))) => Some(index),
            _ => None,
        };
        items.iter().filter_map(|(identity, _)| index(identity)).collect()
    }

    /// What is done with the slide that was chosen.
    fn open(&self) {
        let handler = self.open_handler.borrow().clone();
        if let Some(handler) = handler {
            handler();
        }
    }

    fn press(&self, at: Point, clicks: i32, keys: KeyModifiers) {
        let Some(session) = self.session() else { return };
        let Some(entry) = self.entry_at(at) else { return };
        if self.is_chooser.get() {
            if let Ok(SheetRef::Slide(index)) = entry.view {
                session.edit(|editor| editor.select_slides(&[index], index));
                self.open();
            }
            return;
        }
        let is_toggle = keys.intersects(platform_keys().command_modifiers);
        let is_range = keys.contains(KeyModifiers::SHIFT);
        match entry.view {
            Ok(SheetRef::Slide(index) | SheetRef::Notes(index)) => {
                if clicks == 2 && !is_toggle && !is_range {
                    self.open();
                    return;
                }
                let selected = session.read(|editor| editor.selected_slides().to_vec());
                let keeps = selected.contains(&index) && selected.len() > 1 && !is_toggle && !is_range;
                if is_range {
                    self.select_to(index);
                } else if is_toggle {
                    let mut slides = selected;
                    match slides.iter().position(|slide| *slide == index) {
                        Some(place) if slides.len() > 1 => {
                            slides.remove(place);
                        }
                        Some(_) => {}
                        None => slides.push(index),
                    }
                    let current = if slides.contains(&index) { index } else { slides[slides.len() - 1] };
                    self.anchor.set(current);
                    session.edit(|editor| editor.select_slides(&slides, current));
                } else if !keeps {
                    self.anchor.set(index);
                    session.edit(|editor| editor.select_slides(&[index], index));
                }
                *self.drag.borrow_mut() = ListDrag::Press { from: at, slide: index, keeps };
            }
            Ok(view) => session.edit(|editor| editor.set_view(view)),
            Err(number) => {
                if at.x < entry.rect.x + 22.0 || clicks == 2 {
                    self.toggle_section(number);
                } else {
                    self.select_section(number);
                }
            }
        }
    }

    fn press_right(&self, at: Point) {
        let Some(session) = self.session() else { return };
        let target = match self.entry_at(at).map(|entry| entry.view) {
            Some(Ok(SheetRef::Slide(index) | SheetRef::Notes(index))) => {
                if !session.read(|editor| editor.selected_slides().contains(&index)) {
                    self.anchor.set(index);
                    session.edit(|editor| editor.select_slides(&[index], index));
                }
                ListTarget::Slides
            }
            Some(Ok(view)) => {
                session.edit(|editor| editor.set_view(view));
                ListTarget::Masters
            }
            Some(Err(number)) => {
                self.select_section(number);
                ListTarget::Section(number)
            }
            None => ListTarget::Slides,
        };
        let handler = self.menu_handler.borrow().clone();
        if let Some(handler) = handler {
            handler(target, at);
        }
    }

    fn select_section(&self, number: usize) {
        let Some(session) = self.session() else { return };
        session.edit(|editor| {
            let sections = editor.document().sections();
            let Some(section) = sections.get(number) else { return };
            let slides: Vec<usize> = section.slides.iter().filter_map(|id| editor.document().index_of(*id)).collect();
            if let Some(first) = slides.first() {
                self.anchor.set(*first);
                editor.select_slides(&slides, *first);
            }
        });
    }

    /// Opens or closes a section of the list.
    fn toggle_section(&self, number: usize) {
        let id = self.session().and_then(|session| {
            session.read(|editor| editor.document().sections().get(number).map(|section| section.id.clone()))
        });
        if let Some(id) = id {
            let mut collapsed = self.collapsed.borrow_mut();
            if !collapsed.remove(&id) {
                collapsed.insert(id);
            }
        }
        self.invalidate_measure();
    }

    fn collapse_all(&self, collapses: bool) {
        let sections = self.session().map(|session| session.read(|editor| editor.document().sections()));
        *self.collapsed.borrow_mut() = match (collapses, sections) {
            (true, Some(sections)) => sections.into_iter().map(|section| section.id).collect(),
            _ => HashSet::new(),
        };
        self.invalidate_measure();
    }

    /// Selects from the anchor to a slide.
    fn select_to(&self, index: usize) {
        let Some(session) = self.session() else { return };
        let anchor = self.anchor.get();
        let slides: Vec<usize> = (anchor.min(index)..=anchor.max(index)).collect();
        session.edit(|editor| editor.select_slides(&slides, index));
    }

    fn drag_to(&self, at: Point) {
        let is_far = match &*self.drag.borrow() {
            ListDrag::None => return,
            ListDrag::Press { from, .. } => (at.x - from.x).hypot(at.y - from.y) > 6.0,
            ListDrag::Move { .. } => true,
        };
        if !is_far {
            return;
        }
        let slides = self.slides();
        let Some((last, _)) = slides.last() else { return };
        let is_sorter = self.is_sorter.get();
        // The first slide whose middle is after the pointer, in the row of the pointer.
        let after = slides.iter().find(|(_, rect)| match is_sorter {
            true => at.y < rect.y || at.y < rect.bottom() + GAP / 2.0 && at.x < rect.center().x,
            false => at.y < rect.center().y,
        });
        let to = after.map_or(last + 1, |(index, _)| *index);
        let before = slides.iter().take_while(|(index, _)| *index != to).last();
        let line = match is_sorter {
            true => {
                // At the end of a row the line is after the slide that is there.
                let in_row = before.filter(|(_, rect)| after.is_none_or(|(_, next)| next.y > rect.y && at.y >= rect.y));
                let (x, rect) = match (in_row, after) {
                    (Some((_, rect)), _) => (rect.right() + GAP / 2.0, *rect),
                    (None, Some((_, rect))) => (rect.x - GAP / 2.0, *rect),
                    _ => return,
                };
                (Point::new(x, rect.y), Point::new(x, rect.bottom() - FOOT + 3.0))
            }
            false => {
                let y = match (before, after) {
                    (_, Some((_, rect))) => rect.y - (GAP - 4.0) / 2.0,
                    (Some((_, rect)), None) => rect.bottom() + (GAP - 4.0) / 2.0,
                    _ => return,
                };
                (Point::new(NUMBERS, y), Point::new(self.bounds().width - GAP, y))
            }
        };
        *self.drag.borrow_mut() = ListDrag::Move { to };
        self.line.set_place(Some(line));
        self.bring_into_view_rect(Rect::new(at.x, at.y - 30.0, 1.0, 60.0));
    }

    fn release(&self, keys: KeyModifiers) {
        let drag = std::mem::replace(&mut *self.drag.borrow_mut(), ListDrag::None);
        self.line.set_place(None);
        let Some(session) = self.session() else { return };
        match drag {
            ListDrag::None => {}
            ListDrag::Press { slide, keeps, .. } => {
                if keeps {
                    self.anchor.set(slide);
                    session.edit(|editor| editor.select_slides(&[slide], slide));
                }
            }
            ListDrag::Move { to } => {
                let copies = keys.intersects(platform_keys().command_modifiers);
                session.edit(|editor| {
                    if copies {
                        editor.copy_slides_to(to);
                    } else {
                        editor.move_slides(to);
                    }
                });
            }
        }
    }

    fn key_down(&self, e: &KeyEventArgs) -> bool {
        let Some(session) = self.session() else { return false };
        if self.is_chooser.get() && (e.key_modifiers != KeyModifiers::NONE || matches!(e.key, Key::Delete | Key::Back))
        {
            return false;
        }
        let keys = platform_keys();
        let matches = |gestures: &[KeyGesture]| gestures.iter().any(|gesture| gesture.matches(Some(e)));
        if matches(&keys.copy) {
            return keep(&session, self, session.read(|editor| editor.copy_slides()));
        }
        if matches(&keys.cut) {
            return keep(&session, self, session.edit(|editor| editor.cut_slides()));
        }
        if matches(&keys.paste) {
            paste(&session, self, PasteOption::default());
            return true;
        }
        if matches(&keys.undo) {
            return session.edit(|editor| editor.undo());
        }
        if matches(&keys.redo) {
            return session.edit(|editor| editor.redo());
        }
        if matches(&keys.select_all) {
            session.edit(|editor| {
                let all: Vec<usize> = (0..editor.document().slide_count()).collect();
                let current = editor.slide().unwrap_or(0);
                editor.select_slides(&all, current);
            });
            return true;
        }
        let command = e.key_modifiers.intersects(keys.command_modifiers);
        let shift = e.key_modifiers.contains(KeyModifiers::SHIFT);
        let (slide, count) = session.read(|editor| (editor.slide(), editor.document().slide_count()));
        let Some(slide) = slide else { return self.step_master(e.key) };
        let row = match self.is_sorter.get() {
            true => {
                let slides = self.slides();
                let top = slides.first().map(|(_, rect)| rect.y);
                slides.iter().take_while(|(_, rect)| Some(rect.y) == top).count().max(1)
            }
            false => 1,
        };
        let page = (self.viewport.get().height / self.slides().first().map_or(100.0, |(_, rect)| rect.height + GAP))
            .floor()
            .max(1.0) as usize;
        let to = match e.key {
            Key::Up => slide.saturating_sub(row),
            Key::Down => slide + row,
            Key::Left => slide.saturating_sub(1),
            Key::Right => slide + 1,
            Key::PageUp => slide.saturating_sub(page * row),
            Key::PageDown => slide + page * row,
            Key::Home => 0,
            Key::End => count,
            Key::Delete | Key::Back => return session.edit(|editor| editor.delete_slides()),
            Key::Enter if self.is_sorter.get() => {
                self.open();
                return true;
            }
            Key::Enter => return session.edit(|editor| editor.new_slide(None)),
            _ => return false,
        };
        let to = to.min(count.saturating_sub(1));
        if command {
            return session.edit(|editor| {
                let slides = editor.selected_slides();
                let (first, last) = (slides.first().copied(), slides.last().copied());
                let (Some(first), Some(last)) = (first, last) else { return false };
                match e.key {
                    Key::Up | Key::Left => editor.move_slides(first.saturating_sub(row)),
                    Key::Down | Key::Right => editor.move_slides((last + 1 + row).min(count)),
                    Key::Home => editor.move_slides(0),
                    Key::End => editor.move_slides(count),
                    _ => false,
                }
            });
        }
        if shift {
            self.select_to(to);
        } else {
            self.anchor.set(to);
            session.edit(|editor| editor.select_slides(&[to], to));
        }
        true
    }

    /// Goes to another master or layout.
    fn step_master(&self, key: Key) -> bool {
        let forward = match key {
            Key::Up | Key::Left => false,
            Key::Down | Key::Right => true,
            _ => return false,
        };
        let Some(session) = self.session() else { return false };
        session.edit(|editor| {
            let views = editor.document().master_views();
            let Some(place) = views.iter().position(|view| *view == editor.view()) else { return false };
            let next = if forward { place + 1 } else { place.wrapping_sub(1) };
            if let Some(view) = views.get(next) {
                editor.set_view(*view);
            }
            true
        })
    }
}

/// The line that shows where dragged slides go.
#[repr(C)]
pub struct SlideDropLine {
    base: Control,
    place: Cell<Option<(Point, Point)>>,
}

ferro_class!(SlideDropLine: Control);
ferroui_base::ferro_class_info!(SlideDropLine { new: SlideDropLine::new });
ferro_impl_classes!(SlideDropLine: StyledElementImpl, InteractiveImpl, FerroObjectImpl, ControlImpl);
ferro_impl_classes!(SlideDropLine: LayoutableImpl, InputElementImpl);

impl VisualImpl for SlideDropLine {
    fn render(this: &Self, context: &mut DrawingContext) {
        if let Some((from, to)) = this.place.get() {
            context.draw_line(&pen(ACCENT, 2.0), from, to);
        }
    }
}

impl SlideDropLine {
    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self { base: Control::construct(), place: Cell::new(None) }
    }

    pub fn new() -> Ref<Self> {
        let this = instantiate!(Self::construct());
        this.set_is_hit_test_visible(false);
        this
    }

    fn set_place(&self, place: Option<(Point, Point)>) {
        if self.place.replace(place) != place {
            self.invalidate_visual();
        }
    }
}

/// The slides of a session as small pictures, in sections: one below the other, or as a sorter with
/// many in a row. They can be selected, moved, copied and deleted. While a master is edited, the
/// list has the masters with their layouts.
#[repr(C)]
pub struct SlideList {
    base: TemplatedControl,
    panel: Ref<SlideListPanel>,
    viewer: RefCell<Option<Ref<ScrollViewer>>>,
}

ferro_class!(SlideList: TemplatedControl);
ferroui_base::ferro_class_info!(SlideList {
    new: SlideList::new,
    markup: {
        namespace: "FerroUI.Controls",
        attributes: [TemplatePart("PART_ScrollViewer", type(Ref<ScrollViewer>))],
    },
});
ferro_impl_classes!(SlideList: StyledElementImpl, InteractiveImpl, LayoutableImpl, VisualImpl, ControlImpl);
ferro_impl_classes!(SlideList: InputElementImpl);

ferro_properties! {
    impl SlideList {
        /// Whether the slides are in rows, with their numbers below them.
        pub fn is_sorter_property() -> StyledProperty<bool> {
            FerroProperty::register::<SlideList, _>("IsSorter", false)
        }

        /// The width of a slide of the sorter.
        pub fn item_width_property() -> StyledProperty<f64> {
            FerroProperty::register::<SlideList, _>("ItemWidth", 220.0)
        }
    }
}

impl FerroObjectImpl for SlideList {
    fn on_property_changed(this: &Self, change: &FerroPropertyChangedEventArgs<'_>) {
        Self::parent_on_property_changed(this, change);
        let property = change.property();
        if property == Self::is_sorter_property().as_property() {
            this.panel.is_sorter.set(this.is_sorter());
            this.panel.invalidate_measure();
        } else if property == Self::item_width_property().as_property() {
            this.panel.item_width.set(this.item_width());
            this.panel.invalidate_measure();
        }
    }
}

impl TemplatedControlImpl for SlideList {
    fn on_apply_template(this: &Self, e: &TemplateAppliedEventArgs) {
        Self::parent_on_apply_template(this, e);
        if let Some(old) = this.viewer.borrow_mut().take() {
            old.set_content(None);
        }
        let viewer = e.name_scope().find_as::<ScrollViewer>("PART_ScrollViewer");
        if let Some(viewer) = &viewer {
            viewer.set_content(Some(Rc::new(this.panel.clone())));
        }
        *this.viewer.borrow_mut() = viewer;
    }
}

impl SlideList {
    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self { base: TemplatedControl::construct(), panel: SlideListPanel::new(), viewer: RefCell::default() }
    }

    pub fn new() -> Ref<Self> {
        instantiate!(Self::construct())
    }

    pub fn session(&self) -> Option<Rc<PresentationSession>> {
        self.panel.session()
    }

    /// Shows the slides of a session, or nothing.
    pub fn set_session(&self, session: Option<&Rc<PresentationSession>>) {
        self.panel.set_session(session);
    }

    pub fn is_sorter(&self) -> bool {
        self.get_value(Self::is_sorter_property())
    }

    pub fn set_is_sorter(&self, value: bool) {
        self.set_value(Self::is_sorter_property(), value);
    }

    pub fn item_width(&self) -> f64 {
        self.get_value(Self::item_width_property()).clamp(60.0, 1200.0)
    }

    pub fn set_item_width(&self, value: f64) {
        self.set_value(Self::item_width_property(), value.clamp(60.0, 1200.0));
    }

    /// The part that scrolls and has the focus.
    pub fn panel(&self) -> &Ref<SlideListPanel> {
        &self.panel
    }

    /// The controls of the slides that are seen now.
    pub fn items(&self) -> Vec<Ref<SlideListItem>> {
        self.panel.items.borrow().iter().map(|(_, item)| item.clone()).collect()
    }

    /// Closes all sections, or opens them.
    pub fn collapse_sections(&self, collapses: bool) {
        self.panel.collapse_all(collapses);
    }

    /// Makes the list one to choose a slide in: a click opens it, and nothing can be changed.
    pub(crate) fn set_is_chooser(&self, value: bool) {
        self.panel.is_chooser.set(value);
    }

    /// What a press with the right button does.
    pub(crate) fn set_menu_handler(&self, handler: Option<MenuHandler>) {
        *self.panel.menu_handler.borrow_mut() = handler;
    }

    /// What a double click on a slide does, and Enter in the sorter.
    pub fn set_open_handler(&self, handler: Option<Rc<dyn Fn()>>) {
        *self.panel.open_handler.borrow_mut() = handler;
    }
}
