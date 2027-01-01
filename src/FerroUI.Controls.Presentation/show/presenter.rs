//! What the speaker sees: the slide, what comes next, the notes, and the time.

use super::session::{ShowChange, ShowSession, ShowTool};
use super::surface::ShowSurface;
use super::view::{icon_button, SlideShowView};
use crate::panes::form::{button, label};
use crate::util::solid;
use ferroui_base::input::InputElementImpl;
use ferroui_base::interactivity::InteractiveImpl;
use ferroui_base::layout::{HorizontalAlignment, LayoutableImpl, Orientation, VerticalAlignment};
use ferroui_base::media::{Color, FontWeight, Stretch, TextWrapping};
use ferroui_base::reactive::Subscription;
use ferroui_base::styling::ThemeVariant;
use ferroui_base::threading::{DispatcherPriority, DispatcherTimer};
use ferroui_base::{
    ferro_class, ferro_impl_classes, instantiate, FerroObjectImpl, Ref, StyledElementImpl, Thickness, VisualImpl,
};
use ferroui_controls::{
    Border, Button, ColumnDefinition, Control, ControlImpl, Decorator, Grid, GridLength, GridSplitter, GridUnitType,
    Panel, RowDefinition, ScrollViewer, StackPanel, TextBlock, ThemeVariantScope, Viewbox,
};
use ferroui_presentation::show::Curtain;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

/// The view of the speaker of a running show: the slide with the tools for it, the slide or the
/// effects that come with the next click, the notes, and how long the show runs.
#[repr(C)]
pub struct PresenterView {
    base: Decorator,
    session: RefCell<Option<Rc<ShowSession>>>,
    changes: RefCell<Option<Subscription>>,
    timer: RefCell<Option<Subscription>>,
    view: Ref<SlideShowView>,
    next: Ref<ShowSurface>,
    next_title: Ref<TextBlock>,
    notes: Ref<TextBlock>,
    notes_size: Cell<f64>,
    elapsed: Ref<TextBlock>,
    clock: Ref<TextBlock>,
    counter: Ref<TextBlock>,
    pause: Ref<Button>,
    /// The buttons of the tools, to show which one is used.
    tools: RefCell<Vec<(Option<ShowTool>, Ref<Button>)>>,
    swap: Ref<Button>,
    swap_handler: RefCell<Option<Rc<dyn Fn()>>>,
    /// The slide and the number of its clicks that the next one was shown for.
    next_key: Cell<Option<(Option<usize>, usize)>>,
}

ferro_class!(PresenterView: Decorator);
ferroui_base::ferro_class_info!(PresenterView {
    new: PresenterView::new,
    markup: { namespace: "FerroUI.Controls" },
});
ferro_impl_classes!(PresenterView: StyledElementImpl, InteractiveImpl, ControlImpl, FerroObjectImpl, LayoutableImpl);
ferro_impl_classes!(PresenterView: InputElementImpl, VisualImpl);

fn text(size: f64) -> Ref<TextBlock> {
    let text = TextBlock::new();
    text.set_font_size(size);
    text.set_vertical_alignment(VerticalAlignment::Center);
    text
}

fn row(children: &[Ref<Control>]) -> Ref<StackPanel> {
    let row = StackPanel::new();
    row.set_orientation(Orientation::Horizontal);
    row.set_spacing(8.0);
    for child in children {
        row.children().add(child.clone());
    }
    row
}

fn place(grid: &Grid, child: Ref<Control>, row: i32, column: i32) {
    Grid::set_row(&child, row);
    Grid::set_column(&child, column);
    grid.children().add(child);
}

fn rows(grid: &Grid, lengths: &[GridLength]) {
    for length in lengths {
        let row = RowDefinition::new();
        row.set_height(*length);
        grid.row_definitions().add(row);
    }
}

/// A time of a show as hours, minutes and seconds.
pub(crate) fn time_text(milliseconds: f64) -> String {
    let seconds = (milliseconds.max(0.0) / 1_000.0) as u64;
    format!("{}:{:02}:{:02}", seconds / 3600, seconds / 60 % 60, seconds % 60)
}

impl PresenterView {
    /// Creates the class data; see [`ferroui_base::FerroObject::construct`].
    #[ferroui_base::constructor]
    pub fn construct() -> Self {
        Self {
            base: Decorator::construct(),
            session: RefCell::default(),
            changes: RefCell::default(),
            timer: RefCell::default(),
            view: SlideShowView::new(),
            next: ShowSurface::new(),
            next_title: text(14.0),
            notes: text(18.0),
            notes_size: Cell::new(18.0),
            elapsed: text(28.0),
            clock: text(28.0),
            counter: text(16.0),
            pause: Button::new(),
            tools: RefCell::default(),
            swap: Button::new(),
            swap_handler: RefCell::default(),
            next_key: Cell::new(None),
        }
    }

    pub fn new() -> Ref<Self> {
        let this = instantiate!(Self::construct());
        this.build();
        this
    }

    /// The slide with the keys and the pointer of the show.
    pub fn view(&self) -> &Ref<SlideShowView> {
        &self.view
    }

    /// The notes of the slide that is seen.
    pub fn notes(&self) -> String {
        self.notes.text().map(|text| text.to_string()).unwrap_or_default()
    }

    /// The text that says which slide is seen.
    pub fn counter(&self) -> String {
        self.counter.text().map(|text| text.to_string()).unwrap_or_default()
    }

    /// What the button does that exchanges the screens; without it there is no such button.
    pub fn set_swap_handler(&self, handler: Option<Rc<dyn Fn()>>) {
        self.swap.set_is_visible(handler.is_some());
        *self.swap_handler.borrow_mut() = handler;
    }

    /// Shows a show. `has_audience` says that another view shows it to the audience: that one has
    /// the sounds and the videos.
    pub fn set_session(&self, session: Option<&Rc<ShowSession>>, has_audience: bool) {
        *self.changes.borrow_mut() = None;
        *self.timer.borrow_mut() = None;
        *self.session.borrow_mut() = session.cloned();
        self.view.set_is_companion(has_audience);
        self.view.set_has_buttons(false);
        self.view.set_session(session);
        let Some(session) = session else { return };
        let weak = self.to_ref().downgrade();
        *self.changes.borrow_mut() = Some(session.changed(move |change| {
            if let Some(this) = weak.upgrade() {
                this.on_changed(change);
            }
        }));
        let weak = self.to_ref().downgrade();
        let tick = move || {
            let this = weak.upgrade();
            if let Some(this) = &this {
                this.show_time();
            }
            this.is_some()
        };
        let second = Duration::from_millis(250);
        *self.timer.borrow_mut() = Some(DispatcherTimer::run(tick, second, DispatcherPriority::BACKGROUND));
        self.show_time();
        self.on_changed(ShowChange { slide: true, look: true, options: true, ..ShowChange::default() });
    }

    fn with(&self, run: impl FnOnce(&Rc<ShowSession>)) {
        let session = self.session.borrow().clone();
        if let Some(session) = session {
            run(&session);
        }
    }

    fn on_changed(&self, change: ShowChange) {
        self.with(|session| {
            if change.slide || change.look {
                self.show_next(session, change.slide);
            }
            if change.slide {
                let presentation = session.presentation();
                let count = presentation.slide_count();
                let (notes, place) = match session.slide() {
                    Some(slide) => {
                        let notes = presentation.notes(slide).map(|notes| notes.text_in(notes.all()));
                        (notes.unwrap_or_default(), format!("Slide {} of {count}", slide + 1))
                    }
                    None => (String::new(), "End of slide show".to_owned()),
                };
                self.notes.set_text(Some(&notes.replace('\u{B}', "\n")));
                self.counter.set_text(Some(&place));
            }
            if change.options || change.zoom || change.slide {
                let tool = session.tool();
                let curtain = session.read(|show| show.curtain());
                for (own, button) in &*self.tools.borrow() {
                    let is_on = match own {
                        Some(own) => *own == tool,
                        None => curtain == Curtain::Black,
                    };
                    let color = if is_on { Color::from_rgb(208, 92, 48) } else { Color::from_argb(150, 64, 64, 64) };
                    button.set_background(Some(solid(color)));
                }
                let name = if session.is_timer_running() { "Pause" } else { "Resume" };
                self.pause.set_content(Some(Rc::new(name.to_owned())));
            }
        });
    }

    /// What comes with the next click. While something only moves, that stays the same.
    fn show_next(&self, session: &Rc<ShowSession>, is_new: bool) {
        let steps = session.read(|show| show.steps_left());
        let key = Some((session.slide(), steps));
        if is_new || self.next_key.replace(key) != key {
            self.next_key.set(key);
            let next = session.look_after_next();
            let is_slide = steps == 0;
            let title = match &next {
                Some(_) if is_slide => "Next slide".to_owned(),
                Some(_) => format!("Next animation ({steps} left)"),
                None => "End of slide show".to_owned(),
            };
            self.next_title.set_text(Some(&title));
            self.next.show_slide(session.renderer(), next, session.slide_size());
        }
    }

    fn show_time(&self) {
        self.with(|session| {
            self.elapsed.set_text(Some(&time_text(session.elapsed())));
            let now = crate::session::now();
            self.clock.set_text(Some(&format!("{}:{:02}", now.hour, now.minute)));
        });
    }

    fn change_notes_size(&self, factor: f64) {
        let size = (self.notes_size.get() * factor).clamp(10.0, 72.0);
        self.notes_size.set(size);
        self.notes.set_font_size(size);
    }

    fn icon(&self, name: &str, path: &str, run: impl Fn(&Self, &Rc<ShowSession>) + 'static) -> Ref<Button> {
        let button = icon_button(name, path);
        let weak = self.to_ref().downgrade();
        button.click(move |_, _| {
            if let Some(this) = weak.upgrade() {
                this.with(|session| run(&this, session));
            }
        });
        button
    }

    fn named(&self, name: &str, run: impl Fn(&Self, &Rc<ShowSession>) + 'static) -> Ref<Button> {
        let weak = self.to_ref().downgrade();
        let button = button(name, move || {
            if let Some(this) = weak.upgrade() {
                this.with(|session| run(&this, session));
            }
        });
        // The keys stay with the slide.
        button.set_focusable(false);
        button
    }

    fn build(&self) {
        let star = |value: f64| GridLength::new(value, GridUnitType::Star);
        let grid = Grid::new();
        for length in [star(1.7), GridLength::new(8.0, GridUnitType::Pixel), star(1.0)] {
            let column = ColumnDefinition::new();
            column.set_width(length);
            grid.column_definitions().add(column);
        }
        let heading = GridLength::AUTO;

        // At the left: the time, the slide, and the tools.
        let left = Grid::new();
        rows(&left, &[heading, heading, star(1.0), heading, heading]);
        let end = self.named("End Show", |_, session| session.end());
        self.swap.set_content(Some(Rc::new("Swap Displays".to_owned())));
        self.swap.set_focusable(false);
        self.swap.set_is_visible(false);
        let weak = self.to_ref().downgrade();
        self.swap.click(move |_, _| {
            let handler = weak.upgrade().and_then(|this| this.swap_handler.borrow().clone());
            if let Some(handler) = handler {
                handler();
            }
        });
        place(&left, row(&[end.upcast(), self.swap.clone().upcast()]).upcast(), 0, 0);

        let times = Panel::new();
        self.pause.set_focusable(false);
        let weak = self.to_ref().downgrade();
        self.pause.click(move |_, _| {
            if let Some(this) = weak.upgrade() {
                this.with(|session| session.set_is_timer_running(!session.is_timer_running()));
            }
        });
        let restart = self.named("Restart", |_, session| session.restart_timer());
        times.children().add(row(&[self.elapsed.clone().upcast(), self.pause.clone().upcast(), restart.upcast()]));
        self.clock.set_horizontal_alignment(HorizontalAlignment::Right);
        times.children().add(self.clock.clone());
        times.set_margin(Thickness::new(0.0, 8.0, 0.0, 8.0));
        place(&left, times.upcast(), 1, 0);
        place(&left, self.view.clone().upcast(), 2, 0);

        let tool = |tool: ShowTool, name: &str, path: &str| {
            let button = self.icon(name, path, move |_, session| {
                session.set_tool(if session.tool() == tool { ShowTool::Arrow } else { tool });
            });
            self.tools.borrow_mut().push((Some(tool), button.clone()));
            button.upcast::<Control>()
        };
        let black = self.icon("Black or unblack slide show", "M1 2h14v10H1zM5 13h6v2H5z", |_, session| {
            session.toggle_curtain(Curtain::Black);
        });
        let tools = [
            tool(ShowTool::Laser, "Laser pointer", "M8 5a3 3 0 1 0 0 6 3 3 0 0 0 0-6zM7 0h2v3H7zM7 13h2v3H7zM0 7h3v2H0zM13 7h3v2h-3z"),
            tool(ShowTool::Pen, "Pen", "M2 14l1-4 8-8 3 3-8 8z"),
            tool(ShowTool::Highlighter, "Highlighter", "M2 14h12v2H2zM4 12l1-4 6-6 3 3-6 6z"),
            tool(ShowTool::Eraser, "Eraser", "M1 10l7-8 7 5-6 7H4z"),
            self.icon("See all slides", "M1 2h6v5H1zM9 2h6v5H9zM1 9h6v5H1zM9 9h6v5H9z", |this, _| {
                this.view.show_all_slides();
            })
            .upcast(),
            self.icon(
                "Zoom into the slide",
                "M7 1a6 6 0 1 0 3.5 10.9L14 15.400l1.400-1.400-3.500-3.500A6 6 0 0 0 7 1zm0 2a4 4 0 1 1 0 8 4 4 0 0 1 0-8z",
                |this, _| this.view.toggle_zoom(),
            )
            .upcast(),
            black.clone().upcast(),
            self.icon("More slide show options", "M2 6.500h3v3H2zM6.500 6.500h3v3h-3zM11 6.500h3v3h-3z", |this, _| {
                this.view.show_menu();
            })
            .upcast(),
        ];
        self.tools.borrow_mut().push((None, black));
        let tools = row(&tools);
        tools.set_margin(Thickness::new(0.0, 8.0, 0.0, 8.0));
        place(&left, tools.upcast(), 3, 0);
        let steps = row(&[
            self.icon("Return to the previous slide", "M11 2 3 8l8 6z", |_, session| session.previous()).upcast(),
            self.counter.clone().upcast(),
            self.icon("Advance to the next slide", "M5 2l8 6-8 6z", |_, session| session.next()).upcast(),
        ]);
        steps.set_horizontal_alignment(HorizontalAlignment::Center);
        place(&left, steps.upcast(), 4, 0);
        place(&grid, left.upcast(), 0, 0);

        let splitter = GridSplitter::new();
        splitter.set_background(Some(solid(Color::from_argb(0, 0, 0, 0))));
        splitter.set_focusable(false);
        place(&grid, splitter.upcast(), 0, 1);

        // At the right: what comes next, and the notes.
        let right = Grid::new();
        rows(&right, &[heading, star(1.0), GridLength::new(8.0, GridUnitType::Pixel), heading, star(1.4)]);
        place(&right, self.next_title.clone().upcast(), 0, 0);
        self.next.set_clip_to_bounds(true);
        let next = Viewbox::new();
        next.set_stretch(Stretch::Uniform);
        next.set_child(self.next.clone());
        next.set_vertical_alignment(VerticalAlignment::Top);
        next.set_margin(Thickness::new(0.0, 8.0, 0.0, 0.0));
        place(&right, next.upcast(), 1, 0);
        let splitter = GridSplitter::new();
        splitter.set_background(Some(solid(Color::from_argb(0, 0, 0, 0))));
        splitter.set_focusable(false);
        place(&right, splitter.upcast(), 2, 0);
        let title = label("Notes");
        title.set_font_weight(FontWeight::SemiBold);
        let sizes = row(&[
            title.upcast(),
            self.named("A+", |this, _| this.change_notes_size(1.2)).upcast(),
            self.named("A-", |this, _| this.change_notes_size(1.0 / 1.2)).upcast(),
        ]);
        place(&right, sizes.upcast(), 3, 0);
        self.notes.set_text_wrapping(TextWrapping::Wrap);
        self.notes.set_vertical_alignment(VerticalAlignment::Top);
        let viewer = ScrollViewer::new();
        viewer.set_content(Some(Rc::new(self.notes.clone())));
        viewer.set_margin(Thickness::new(0.0, 8.0, 0.0, 0.0));
        viewer.set_focusable(false);
        place(&right, viewer.upcast(), 4, 0);
        place(&grid, right.upcast(), 0, 2);

        let border = Border::new();
        border.set_background(Some(solid(Color::from_rgb(28, 28, 28))));
        border.set_padding(Thickness::uniform(16.0));
        border.set_child(grid);
        let scope = ThemeVariantScope::new();
        scope.set_requested_theme_variant(Some(ThemeVariant::dark()));
        scope.set_child(border);
        self.set_child(scope);
    }
}
